import { useState } from 'react';
import {
  Activity, ArrowRight, BookMarked, BookOpen, Bot, CheckCircle2, Compass, Download,
  FileText, Globe, HardDrive, MapPin, Moon, Shield, ShieldAlert, Sun, WifiOff
} from 'lucide-react';
import { useLang } from '../i18n';
import { useTheme } from '../theme';
import type { PageId, SystemSnapshot } from '../types';

export function WelcomeSplash({
  snap,
  onEnter,
  onClose,
  onOpenFirstRun,
  onOpenCredits,
}: {
  snap: SystemSnapshot;
  onEnter: (targetPage?: PageId, opts?: { setupCatalogMap?: boolean }) => void;
  onClose: (dontShowAgain: boolean) => void;
  onOpenFirstRun?: () => void;
  onOpenCredits?: () => void;
}) {
  const { lang, setLang } = useLang();
  const { theme, toggleTheme } = useTheme();
  const isEn = lang === 'en';
  const [dontShowAgain, setDontShowAgain] = useState(
    () => localStorage.getItem('siginak_hide_splash') === '1'
  );

  const launch = (targetPage?: PageId, opts?: { setupCatalogMap?: boolean }) => {
    if (dontShowAgain) {
      localStorage.setItem('siginak_hide_splash', '1');
    } else {
      localStorage.removeItem('siginak_hide_splash');
    }
    onClose(dontShowAgain);
    onEnter(targetPage, opts);
  };

  const readiness = [
    {
      label: isEn ? 'Storage Vault' : 'Arşiv Diski',
      value: snap.usb_found
        ? `${snap.disk_free_gb} GB ${isEn ? 'free' : 'boş'}`
        : (isEn ? 'Select Disk' : 'Disk Seçilmedi'),
      ok: snap.usb_found,
      icon: HardDrive,
    },
    {
      label: 'Kiwix ZIM',
      value: `${snap.zim_count} ${isEn ? 'archives' : 'arşiv'}`,
      ok: snap.zim_count > 0,
      icon: BookOpen,
    },
    {
      label: isEn ? 'PDF Manuals' : 'PDF Kütüphane',
      value: `${snap.pdf_count} PDF`,
      ok: snap.pdf_count > 0,
      icon: FileText,
    },
    {
      label: isEn ? 'Local AI (GGUF)' : 'Yerel AI (GGUF)',
      value: `${snap.models.length} ${isEn ? 'models' : 'model'}`,
      ok: snap.models.length > 0,
      icon: Bot,
    },
    {
      label: isEn ? 'Offline Maps' : 'Çevrimdışı Harita',
      value: snap.has_sat_pmtiles
        ? (isEn ? 'Vector + Sat' : 'Vektör + Uydu')
        : snap.has_vector_pmtiles
          ? (isEn ? 'Vector Ready' : 'Vektör Hazır')
          : (isEn ? 'Base + 207K POI' : 'Taban + 207K POI'),
      ok: true,
      icon: Globe,
    },
  ];

  const shortcuts: {
    page: PageId;
    title: string;
    desc: string;
    icon: any;
    accent: string;
    opts?: { setupCatalogMap?: boolean };
  }[] = [
    {
      page: 'dashboard',
      title: isEn ? 'Command Dashboard' : 'Ana Komuta Merkezi',
      desc: isEn ? 'System health, AI hot-swap, LAN QR & quick actions' : 'Sistem sağlığı, AI geçişi, LAN QR ve hızlı komutlar',
      icon: Activity,
      accent: 'text-[#38bdf8]',
    },
    {
      page: 'disaster_ops',
      title: isEn ? 'Disaster & Survival' : 'Afet, Yangın & Kurtarma',
      desc: isEn ? 'Earthquake rescue, fire, floods, go-bag, SDR & FM lab' : 'Deprem enkazı, yangın, sel, 72s çanta, telsiz & FM lab',
      icon: ShieldAlert,
      accent: 'text-[#ef4444]',
    },
    {
      page: 'map',
      title: isEn ? 'Turkey & World Map' : 'Türkiye & Dünya Haritası',
      desc: isEn ? 'Offline vector/satellite tiles, elevation & shelters' : 'Çevrimdışı vektör/uydu harita, yükseklik ve toplanma alanı',
      icon: MapPin,
      accent: 'text-[#f59e0b]',
    },
    {
      page: 'pdf',
      title: isEn ? 'PDF & OCR Reader' : 'PDF & OCR Okuyucu',
      desc: isEn ? '230+ offline field manuals with instant OCR & translation' : '230+ çevrimdışı kılavuz, OCR tarama ve anlık çeviri',
      icon: FileText,
      accent: 'text-[#10b981]',
    },
    {
      page: 'search_kiwix',
      title: isEn ? 'Universal Search & AI' : 'Kiwix & Yapay Zeka',
      desc: isEn ? 'Search Wikipedia, offline libraries & local RAG Q&A' : 'Wikipedia, ansiklopedi araması ve yerel RAG sohbeti',
      icon: Compass,
      accent: 'text-[#38bdf8]',
    },
    {
      page: 'setup',
      title: isEn ? 'Setup & World Maps' : 'Kurulum & Dünya Haritası',
      desc: isEn ? 'Choose disk, ready kits from 16 GB up to 1 TB / MAX' : 'Disk seçimi, 16 GB’dan 1 TB / MAX’a hazır paketler',
      icon: Download,
      accent: 'text-[#f59e0b]',
      opts: { setupCatalogMap: false },
    },
  ];

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-[#0b1120]/95 p-4 md:p-6 backdrop-blur-sm">
      <div className="w-full max-w-4xl rounded-2xl border border-[#334155] bg-[#111827] p-5 md:p-7 shadow-2xl space-y-5">
        {/* Top Row: Brand + Language + Theme Controls */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#1e293b] pb-4">
          <div className="flex items-center gap-3">
            <div className="rounded-xl border border-[#f59e0b]/50 bg-[#f59e0b]/15 p-2.5">
              <Shield className="h-7 w-7 text-[#f59e0b]" />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h1 className="text-lg md:text-xl font-bold tracking-tight text-[#f8fafc]">
                  {isEn ? 'SHELTER PORTAL v3' : 'SIĞINAK PORTAL v3'}
                </h1>
                <span className="inline-flex items-center gap-1 rounded-full border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-0.5 font-mono text-[10px] font-bold text-[#56e5a9]">
                  <WifiOff className="h-3 w-3" />
                  {isEn ? '100% OFFLINE READY' : '%100 İNTERNETSİZ'}
                </span>
              </div>
              <p className="text-xs text-[#94a3b8] mt-0.5">
                {isEn
                  ? 'Offline Knowledge • Maps • Medical Triage • Local AI • Emergency Radio & LAN Mesh'
                  : 'Çevrimdışı Bilgi • Harita • Tıbbi Triyaj • Yerel Yapay Zeka • Acil Telsiz & LAN Ağ'}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={() => setLang(lang === 'tr' ? 'en' : 'tr')}
              className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-1.5 font-mono text-xs font-bold text-[#e2e8f0] hover:border-[#38bdf8] transition"
            >
              {lang === 'tr' ? '🇹🇷 TR / EN' : '🇬🇧 EN / TR'}
            </button>
            <button
              onClick={toggleTheme}
              className="flex items-center gap-1.5 rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-bold text-[#e2e8f0] hover:border-[#f59e0b] transition"
              title={isEn ? 'Switch Light/Dark theme' : 'Açık / Koyu tema değiştir'}
            >
              {theme === 'light' ? <Moon className="h-3.5 w-3.5 text-[#38bdf8]" /> : <Sun className="h-3.5 w-3.5 text-[#f59e0b]" />}
              <span>{theme === 'light' ? (isEn ? 'Dark Mode' : 'Koyu Tema') : (isEn ? 'Light Mode' : 'Beyaz Tema')}</span>
            </button>
          </div>
        </div>

        {/* System Readiness Strip */}
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-5">
          {readiness.map((item) => {
            const Icon = item.icon;
            return (
              <div
                key={item.label}
                className="rounded-xl border border-[#1e293b] bg-[#0b1120] p-2.5 flex items-center gap-2.5"
              >
                <Icon className={`h-4 w-4 shrink-0 ${item.ok ? 'text-[#56e5a9]' : 'text-[#f59e0b]'}`} />
                <div className="min-w-0">
                  <div className="text-[10px] font-medium text-[#94a3b8] truncate">{item.label}</div>
                  <div className="font-mono text-xs font-bold text-[#f8fafc] truncate">{item.value}</div>
                </div>
              </div>
            );
          })}
        </div>

        {/* Quick Entry Modules */}
        <div className="space-y-2">
          <div className="text-[11px] font-bold uppercase tracking-wider text-[#94a3b8]">
            {isEn ? 'Quick Start Workspace' : 'Doğrudan Başlatılacak Modül'}
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 md:grid-cols-3">
            {shortcuts.map((sc) => {
              const Icon = sc.icon;
              return (
                <button
                  key={sc.page}
                  onClick={() => launch(sc.page, sc.opts)}
                  className="group rounded-xl border border-[#334155] bg-[#0b1120] p-3.5 text-left transition hover:border-[#f59e0b] hover:-translate-y-0.5"
                >
                  <div className="flex items-center justify-between">
                    <Icon className={`h-4 w-4 ${sc.accent}`} />
                    <ArrowRight className="h-3.5 w-3.5 text-[#64748b] group-hover:text-[#f59e0b] transition" />
                  </div>
                  <div className="mt-2 text-xs font-bold text-[#f8fafc]">{sc.title}</div>
                  <div className="mt-0.5 text-[11px] text-[#94a3b8] leading-snug">{sc.desc}</div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Footer Controls */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#1e293b] pt-4">
          <label className="flex items-center gap-2 text-xs text-[#94a3b8] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={dontShowAgain}
              onChange={(e) => setDontShowAgain(e.target.checked)}
              className="accent-[#f59e0b]"
            />
            <span>
              {isEn
                ? 'Skip welcome screen on next startup (can reopen anytime from top bar)'
                : 'Sonraki açılışta doğrudan portala geç (üst çubuktan her zaman açılabilir)'}
            </span>
          </label>

          <div className="flex flex-wrap items-center gap-2">
            {onOpenFirstRun && (
              <button
                onClick={() => { onClose(dontShowAgain); onOpenFirstRun(); }}
                className="flex items-center gap-1.5 rounded-xl border border-[#10b981]/45 bg-[#10b981]/15 px-3.5 py-2.5 text-xs font-bold text-[#6ee7b7] hover:bg-[#10b981]/25 transition"
              >
                <Download className="h-3.5 w-3.5" />
                <span>{isEn ? 'First Setup & Drive' : 'İlk Kurulum & Disk'}</span>
              </button>
            )}
            {onOpenCredits && (
              <button
                onClick={() => { onClose(dontShowAgain); onOpenCredits(); }}
                className="flex items-center gap-1.5 rounded-xl border border-[#334155] bg-[#0b1120] px-3.5 py-2.5 text-xs font-semibold text-[#cbd5e1] hover:border-[#38bdf8] transition"
              >
                <BookMarked className="h-3.5 w-3.5 text-[#38bdf8]" />
                <span>{isEn ? 'Credits' : 'Kaynakça'}</span>
              </button>
            )}
            <button
              autoFocus
              onClick={() => launch('dashboard')}
              className="flex items-center gap-2 rounded-xl bg-[#f59e0b] px-5 py-2.5 text-xs font-bold text-[#0b1120] shadow-lg hover:bg-[#fbbf24] transition"
            >
              <CheckCircle2 className="h-4 w-4" />
              <span>{isEn ? 'Enter Portal' : 'Portala Gir'}</span>
              <ArrowRight className="h-4 w-4" />
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

