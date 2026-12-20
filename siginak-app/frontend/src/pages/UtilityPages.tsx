import { Activity, BookMarked, Compass, Copy, Eye, FileCheck2, Users, Wifi } from 'lucide-react';
import { A11yKioskPanel } from '../components/A11yKioskPanel';
import { CommunityBoardPanel } from '../components/CommunityBoardPanel';
import { CreditsPanel } from '../components/CreditsPanel';
import { DiskCloneUpdateDiagPanel } from '../components/DiskCloneUpdateDiagPanel';
import { DocStudioPanel } from '../components/DocStudioPanel';
import { MapFieldJournalPanel } from '../components/MapFieldJournalPanel';
import { useLang } from '../i18n';
import type { PageId, SystemSnapshot } from '../types';

export function CreditsPage() {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#38bdf8] flex flex-wrap items-center justify-between gap-2">
        <div className="space-y-0.5">
          <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#38bdf8]">
            <BookMarked className="h-4 w-4" />
            <span>{isEn ? 'OPEN-SOURCE ATTRIBUTION & CREDITS' : 'AÇIK KAYNAK ATIFLARI & KAYNAKÇA'}</span>
          </div>
          <h1 className="text-lg font-bold text-[#f8fafc]">
            {isEn ? 'Third-Party Projects, Licenses & Acknowledgements' : 'Kaynakça, Lisanslar ve Teşekkürler'}
          </h1>
        </div>
        <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 font-mono text-[11px] font-bold text-[#7bd0ff]">
          CREDITS.md
        </span>
      </div>
      <CreditsPanel isEn={isEn} />
    </div>
  );
}

export function KioskA11yPage({
  snap,
  onRefresh,
}: {
  snap: SystemSnapshot;
  onRefresh: () => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#f59e0b]">
        <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#f59e0b]">
          <Eye className="h-4 w-4" />
          <span>{isEn ? 'ACCESSIBILITY & SCHOOL/SHELTER KIOSK' : 'ERİŞİLEBİLİRLİK & SIĞINAK / OKUL KİOSK MODU'}</span>
        </div>
        <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
          {isEn ? 'Display Readability & PIN-Protected Public Terminal' : 'Büyük Yazı, Yüksek Kontrast & PIN Korumalı Kiosk Kilidi'}
        </h1>
        <p className="mt-0.5 text-xs text-[#94a3b8]">
          {isEn
            ? 'Configure elder-friendly typography, audio announcements, or lock shared PCs strictly to educational & medical archives.'
            : 'Yaşlı/görme kolaylığı için yazı büyütme ve sesli okuma ayarlayın veya ortak bilgisayarları yalnızca kütüphane kullanımına kilitleyin.'}
        </p>
      </div>
      <A11yKioskPanel snap={snap} isEn={isEn} onRefresh={onRefresh} />
    </div>
  );
}

export function CommunityBoardPage({
  snap,
  onToggleLan,
  onOpenMapPin,
  onOpenFieldForms,
}: {
  snap: SystemSnapshot;
  onToggleLan: (enable: boolean) => void;
  onOpenMapPin: (lat: number, lon: number, note: string) => void;
  onOpenFieldForms: () => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#38bdf8] flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#38bdf8]">
            <Users className="h-4 w-4" />
            <span>{isEn ? 'OFF-GRID NEIGHBORHOOD & SHELTER BOARD' : 'İNTERNETSİZ MAHALLE / SIĞINAK İHBAR & PAYLAŞIM PANOSU'}</span>
          </div>
          <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
            {isEn ? 'LAN Community Share Board (/pano)' : 'LAN Topluluk Paylaşım Panosu (/pano)'}
          </h1>
          <p className="mt-0.5 text-xs text-[#94a3b8]">
            {isEn
              ? 'Phones on the same Wi-Fi/Hotspot scan the QR to submit notes, coordinates, photos or voice alerts directly into the map journal.'
              : 'Hotspot veya aynı Wi-Fi ağındaki telefonlar karekod okutarak not, konum, fotoğraf veya sesli ihbar bırakabilir.'}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => onToggleLan(!snap.lan_enabled)}
            className={`rounded-lg border px-3 py-1.5 text-xs font-bold ${
              snap.lan_enabled
                ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]'
                : 'border-[#f59e0b]/50 bg-[#f59e0b] text-[#0b1120]'
            }`}
          >
            <Wifi className="inline h-3.5 w-3.5 mr-1" />
            {snap.lan_enabled
              ? (isEn ? 'LAN Active' : 'LAN Erişimi Açık')
              : (isEn ? 'Enable LAN Share' : 'LAN Paylaşımını Aç')}
          </button>
          <button
            type="button"
            onClick={onOpenFieldForms}
            className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#cbd5e1] hover:border-[#38bdf8]"
          >
            {isEn ? 'Field Forms →' : 'Saha Formları →'}
          </button>
        </div>
      </div>
      <CommunityBoardPanel snap={snap} isEn={isEn} onOpenMapPin={onOpenMapPin} />
    </div>
  );
}

export function DiskClonePage({
  snap,
  onRefresh,
  onNavigate,
}: {
  snap: SystemSnapshot;
  onRefresh: () => void;
  onNavigate: (p: PageId) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#38bdf8] flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#38bdf8]">
            <Copy className="h-4 w-4" />
            <span>{isEn ? 'USB DELTA CLONE & SIGNED BUNDLES' : 'USB DİSK KLONLAMA & ED25519 İMZALI GÜNCELLEME'}</span>
          </div>
          <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
            {isEn ? 'Clone to Second Drive & Offline Signed Packages' : 'İkinci USB Bellege Eşitleme & İmzalı Çevrimdışı Paketler'}
          </h1>
        </div>
        <button
          type="button"
          onClick={() => onNavigate('diag_report')}
          className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:border-[#38bdf8]"
        >
          <Activity className="inline h-3.5 w-3.5 mr-1" />
          {isEn ? 'Open Diagnostics Report' : 'Teşhis Raporunu Aç'}
        </button>
      </div>
      <DiskCloneUpdateDiagPanel snap={snap} isEn={isEn} onRefresh={onRefresh} initialSub="clone" lockSub />
    </div>
  );
}

export function DiagReportPage({
  snap,
  onRefresh,
  onNavigate,
}: {
  snap: SystemSnapshot;
  onRefresh: () => void;
  onNavigate: (p: PageId) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#10b981] flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#56e5a9]">
            <Activity className="h-4 w-4" />
            <span>{isEn ? 'PLUG & CHECK ARCHIVE HEALTH REPORT' : 'DİSKİ TAK & KONTROL ET — TEŞHİS RAPORU'}</span>
          </div>
          <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
            {isEn ? 'Local Library Integrity Audit & Printable PDF' : 'Yerel Kütüphane Bütünlük, Disk & Pil Teşhis Raporu (PDF)'}
          </h1>
        </div>
        <button
          type="button"
          onClick={() => onNavigate('disk_clone')}
          className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:border-[#38bdf8]"
        >
          <Copy className="inline h-3.5 w-3.5 mr-1" />
          {isEn ? 'Disk Clone & Signed Update' : 'Disk Klon & İmza Güncelle'}
        </button>
      </div>
      <DiskCloneUpdateDiagPanel snap={snap} isEn={isEn} onRefresh={onRefresh} initialSub="diag" lockSub />
    </div>
  );
}

export function MapJournalPage({
  snap,
  onOpenMapPin,
}: {
  snap: SystemSnapshot;
  onOpenMapPin: (lat: number, lon: number, note: string) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#38bdf8]">
        <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#38bdf8]">
          <Compass className="h-4 w-4" />
          <span>{isEn ? 'FIELD LOG, VOICE NOTE, SKETCH & SUN COMPASS' : 'SAHA GÜNLÜĞÜ, KROKİ, SES KAYDI & GÜNEŞ PUSULASI'}</span>
        </div>
        <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
          {isEn ? 'Map Field Journal & Sketch Studio' : 'Harita Üzerinde Saha Günlüğü & Kroki'}
        </h1>
        <p className="mt-0.5 text-xs text-[#94a3b8]">
          {isEn
            ? 'Record pinned voice notes, photos, hand-drawn tactical sketches, or sun-shadow bearings offline and export as QR, GPX, KML, or ATAK CoT.'
            : 'Harita koordinatlarına ses kaydı, fotoğraf, kroki ve GPS olmadan güneş pusulasıyla yön ekleyin; QR, GPX, KML veya ATAK CoT çıktısı alın.'}
        </p>
      </div>
      <MapFieldJournalPanel isEn={isEn} hasWhisper={snap.services.has_whisper} onOpenMapPin={onOpenMapPin} />
    </div>
  );
}

export function DocStudioPage() {
  const { lang } = useLang();
  const isEn = lang === 'en';
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#f59e0b]">
        <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#f59e0b]">
          <FileCheck2 className="h-4 w-4" />
          <span>{isEn ? 'OFFLINE OFFICIAL FORMS & SHA-256 QR PRINT' : 'RESMİ TUTANAKLAR, DAĞITIM ÇİZELGESİ & QR BASKI'}</span>
        </div>
        <h1 className="mt-1 text-lg font-bold text-[#f8fafc]">
          {isEn ? 'Offline Document & Field Report Studio' : 'Çevrimdışı Belge & Tutanak Stüdyosu'}
        </h1>
        <p className="mt-0.5 text-xs text-[#94a3b8]">
          {isEn
            ? 'Prepare signed/hashed damage assessments, emergency contact sheets, ration distribution logs, and formal petitions for direct printing or QR sharing.'
            : 'Hasar tespit tutanağı, acil iletişim listesi, erzak dağıtım çizelgesi ve resmi dilekçeleri hazırlayıp SHA-256 QR doğrulamasıyla PDF yazdırın.'}
        </p>
      </div>
      <DocStudioPanel isEn={isEn} />
    </div>
  );
}

