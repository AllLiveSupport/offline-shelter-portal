import { useEffect, useState } from 'react';
import {
  Activity, AlertTriangle, Backpack, BatteryCharging, BatteryLow, BookOpen, Bot, CheckCircle2,
  ClipboardList, Compass, Copy, Cpu, Download, Eye, FileCheck2, FileText, Flame, FolderOpen, HardDrive, HeartPulse,
  Languages, MapPin, Mic, QrCode, Radio, Shield, ShieldAlert, Users, Waves, Wifi, Wrench, Zap
} from 'lucide-react';
import { QrCanvas } from '../components/QrCanvas';
import { LOGISTICS_STORAGE_KEY } from '../components/ShelterLogisticsPanel';
import { computeLogisticsBudget, INITIAL_LOGISTICS_STATE } from '../utils/shelterLogistics';
import { useLang } from '../i18n';
import type { HotspotStatus, PageId, SelfTestResponse, SystemSnapshot } from '../types';

export function Dashboard({
  snap,
  onNavigate,
  onSelectShortcut,
  onOpenDisasterTab,
  onQuickAi,
  onToggleLan,
  onRefresh,
}: {
  snap: SystemSnapshot;
  onNavigate: (p: PageId) => void;
  onSelectShortcut?: (key: string, page: PageId, subTab?: string) => void;
  onOpenDisasterTab?: (tab: 'quake' | 'fire' | 'flood' | 'gobag' | 'logistics') => void;
  onQuickAi: (model: string) => void;
  onToggleLan: () => void;
  onRefresh?: () => Promise<void> | void;
}) {
  const { t, lang } = useLang();
  const isEn = lang === 'en';
  const [selfTest, setSelfTest] = useState<SelfTestResponse | null>(null);
  const [selfBusy, setSelfBusy] = useState(false);
  const [ecoBusy, setEcoBusy] = useState(false);
  const [hotspotStatus, setHotspotStatus] = useState<HotspotStatus | null>(null);
  const [hsSsid, setHsSsid] = useState('SIGINAK-PORTAL');
  const [hsPass, setHsPass] = useState('Siginak2025');
  const [hsBand, setHsBand] = useState<'bg' | 'a'>('bg');
  const [hsBusy, setHsBusy] = useState(false);
  const [hsMsg, setHsMsg] = useState('');
  const [hsGuideOpen, setHsGuideOpen] = useState(false);
  const [hsConfigOpen, setHsConfigOpen] = useState(false);
  const [logisticsState, setLogisticsState] = useState(() => {
    try {
      const saved = localStorage.getItem(LOGISTICS_STORAGE_KEY);
      if (saved) {
        const j = JSON.parse(saved);
        if (j?.household && Array.isArray(j?.items)) return j;
      }
    } catch {}
    return INITIAL_LOGISTICS_STATE;
  });

  const loadHotspot = async () => {
    try {
      const r = await fetch('/api/hotspot/status');
      const j = await r.json();
      if (j?.status) setHotspotStatus(j.status);
      if (j?.config?.ssid) setHsSsid(j.config.ssid);
      if (j?.config?.password) setHsPass(j.config.password);
      if (j?.config?.band === 'a' || j?.config?.band === 'bg') setHsBand(j.config.band);
    } catch {}
  };

  useEffect(() => {
    loadHotspot();
    fetch('/api/disk-state')
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => {
        if (j?.supply_inventory?.household && Array.isArray(j?.supply_inventory?.items)) {
          setLogisticsState(j.supply_inventory);
        }
      })
      .catch(() => {});
  }, []);

  const startHotspot = async (simulate = false) => {
    setHsBusy(true);
    setHsMsg('');
    try {
      const r = await fetch('/api/hotspot/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          ssid: hsSsid,
          password: hsPass,
          band: hsBand,
          captive_redirect: true,
          simulate,
        }),
      });
      const j = await r.json();
      if (j?.status) setHotspotStatus(j.status);
      if (!j?.ok) {
        setHsMsg(j?.error || (isEn ? 'Hotspot could not start automatically.' : 'Hotspot otomatik başlatılamadı.'));
        setHsGuideOpen(true);
      } else {
        setHsMsg(
          isEn
            ? `AP Active (${j.status?.active_ssid}) — LAN & Captive Portal open!`
            : `AP Yayında (${j.status?.active_ssid}) — LAN & Captive Portal açık!`
        );
      }
      await onRefresh?.();
    } catch (e: any) {
      setHsMsg(String(e?.message || e));
    }
    setHsBusy(false);
  };

  const stopHotspot = async () => {
    setHsBusy(true);
    setHsMsg('');
    try {
      const r = await fetch('/api/hotspot/stop', { method: 'POST' });
      const j = await r.json();
      if (j?.status) setHotspotStatus(j.status);
      setHsMsg(isEn ? 'Hotspot stopped.' : 'Hotspot durduruldu.');
      await onRefresh?.();
    } catch {}
    setHsBusy(false);
  };

  const runSelfTest = async () => {
    setSelfBusy(true);
    try {
      const r = await fetch('/api/system/self-test', { method: 'POST' });
      const j = await r.json();
      setSelfTest(j);
    } catch {}
    setSelfBusy(false);
  };

  const applyEco = async (body: Record<string, unknown>) => {
    setEcoBusy(true);
    try {
      await fetch('/api/system/eco', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      await onRefresh?.();
    } catch {}
    setEcoBusy(false);
  };
  const qrUrl = snap.lan_enabled
    ? `https://${snap.lan_ip}:${snap.https_port}`
    : `http://127.0.0.1:${snap.http_port}`;

  const usedGb = Math.max(0, snap.disk_total_gb - snap.disk_free_gb);
  const usedPct = snap.disk_total_gb > 0 ? Math.min(100, Math.round((usedGb / snap.disk_total_gb) * 100)) : 0;

  return (
    <div className="space-y-4">
      {/* Flagship Mission-Critical Disaster Quick Launch Banner */}
      <div className="tactical-panel rounded-xl p-4 border-l-4 border-l-[#ef4444] flex flex-wrap items-center justify-between gap-4">
        <div className="space-y-1 max-w-xl">
          <div className="flex items-center gap-2 font-mono text-[10px] font-bold uppercase tracking-wider text-[#fca5a5]">
            <ShieldAlert className="h-3.5 w-3.5 text-[#ef4444]" />
            <span>{isEn ? 'CRITICAL INCIDENT & 72-HOUR SURVIVAL FIELD MANUALS' : 'KRİTİK AFET MÜDAHALE, ENKAZ KURTARMA & 72 SAAT HAZIRLIK'}</span>
          </div>
          <h2 className="text-sm sm:text-base font-bold text-[#f8fafc]">
            {isEn
              ? 'Earthquake Rubble Rescue • LPG Cylinder Fire • Flash Floods • Go-Bag'
              : 'Deprem Anı & Enkaz Kurtarma • Yanan Tüp Söndürme • Sel • Akıllı Acil Çanta'}
          </h2>
        </div>

        <div className="flex flex-wrap gap-2">
          {[
            { tab: 'quake' as const, label: isEn ? 'Earthquake & Rescue' : 'Deprem & Kurtarma', icon: AlertTriangle, col: 'text-[#ffc174] border-[#f59e0b]/40 bg-[#f59e0b]/10' },
            { tab: 'fire' as const, label: isEn ? 'Fire & Gas Tank' : 'Yangın & Tüp', icon: Flame, col: 'text-[#fca5a5] border-[#ef4444]/40 bg-[#ef4444]/10' },
            { tab: 'flood' as const, label: isEn ? 'Flood & Car' : 'Sel & Araç', icon: Waves, col: 'text-[#7bd0ff] border-[#38bdf8]/40 bg-[#38bdf8]/10' },
            { tab: 'gobag' as const, label: isEn ? '72h Go-Bag' : 'Acil Çanta', icon: Backpack, col: 'text-[#56e5a9] border-[#10b981]/40 bg-[#10b981]/10' },
          ].map((b) => {
            const Icon = b.icon;
            return (
              <button
                key={b.label}
                onClick={() => onOpenDisasterTab ? onOpenDisasterTab(b.tab) : onNavigate('disaster_ops')}
                className={`flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-bold transition hover:scale-[1.02] ${b.col}`}
              >
                <Icon className="h-3.5 w-3.5" />
                <span>{b.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Left + Center Main Column */}
        <div className="space-y-4 lg:col-span-8">
          {/* AI & Disk Telemetry Strip */}
          <div className="tactical-panel rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-[#94a3b8]">
                <Cpu className="h-4 w-4 text-[#f59e0b]" />
                <span>{t.dash.aiTitle}</span>
              </div>
              <span className="font-mono text-xs text-[#56e5a9] flex items-center gap-1.5">
                <span className={`h-2 w-2 rounded-full ${snap.services.ai_ready ? 'bg-[#10b981]' : snap.services.ai ? 'bg-[#38bdf8] animate-ping' : 'bg-[#64748b]'}`} />
                {snap.services.ai_ready
                  ? `${t.dash.aiReady}: ${snap.services.active_ai_model}`
                  : snap.services.ai
                    ? `${t.dash.aiLoading}: ${snap.services.active_ai_model || ''}`
                    : t.dash.aiIdle}
              </span>
            </div>
            <div className="flex flex-wrap gap-2">
              {snap.models.filter((m) => !m.is_embedding).map((m) => {
                const act = snap.services.active_ai_model === m.filename;
                return (
                  <button
                    key={m.filename}
                    onClick={() => onQuickAi(m.filename)}
                    className={`rounded-lg border px-3 py-1.5 text-xs font-semibold transition ${
                      act
                        ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120] shadow-md shadow-[#f59e0b]/20'
                        : 'border-[#334155] bg-[#070b16] text-[#e2e8f0] hover:border-[#f59e0b]'
                    }`}
                  >
                    {m.filename.replace('.Q4_K_M.gguf', '').replace('-abliterated', '')} ({m.size_gb}G{m.filename.includes('4B') ? ` • ${t.dash.aiQuickFast}` : ''})
                  </button>
                );
              })}
              {snap.models.length === 0 && (
                <button onClick={() => onNavigate('setup')} className="rounded-lg border border-[#38bdf8]/40 px-3 py-1.5 text-xs text-[#7bd0ff]">
                  {t.dash.downloadModel}
                </button>
              )}
            </div>
            <div className="flex flex-wrap items-center justify-between gap-3 pt-1 text-xs">
              <div className="flex items-center gap-2 font-mono text-[#94a3b8]">
                <HardDrive className="h-4 w-4 text-[#38bdf8]" />
                <span>{t.dash.usbStorage}: {usedGb.toFixed(0)} / {snap.disk_total_gb.toFixed(0)} GB ({t.dash.free}: {snap.disk_free_gb} GB)</span>
              </div>
              <div className="w-48 h-2 rounded-full bg-[#070b16] overflow-hidden border border-[#1e293b]">
                <div className="h-full bg-gradient-to-r from-[#38bdf8] to-[#10b981]" style={{ width: `${usedPct}%` }} />
              </div>
            </div>
          </div>

          {/* 6 Main Bento Cards */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
            {[
              {
                page: 'search_kiwix' as PageId,
                icon: BookOpen,
                tag: `${snap.zim_count} ZIM`,
                title: t.dash.cards.kiwixTitle,
                desc: t.dash.cards.kiwixDesc,
                cta: t.dash.cards.kiwixCta,
                status: !snap.runtime?.has_kiwix_bin
                  ? (isEn ? 'ENGINE MISSING' : 'MOTOR EKSİK')
                  : snap.services.kiwix
                    ? t.dash.running
                    : snap.zim_count > 0
                      ? t.dash.ready
                      : (isEn ? 'NO ZIM' : 'ZİM YOK'),
                warn: !snap.runtime?.has_kiwix_bin || snap.zim_count === 0,
                accent: 'text-[#38bdf8]',
                glow: 'hover:border-[#38bdf8]',
              },
              {
                page: 'map' as PageId,
                icon: MapPin,
                tag: '207.9K POI',
                title: t.dash.cards.mapTitle,
                desc: t.dash.cards.mapDesc,
                cta: t.dash.cards.mapCta,
                status: snap.has_sat_pmtiles
                  ? (isEn ? 'VECTOR+SAT' : 'VEKTÖR+UYDU')
                  : snap.has_vector_pmtiles
                    ? (isEn ? 'VECTOR' : 'VEKTÖR')
                    : (isEn ? 'ATLAS+POI ✓' : 'ATLAS+POI ✓'),
                warn: false,
                accent: 'text-[#f59e0b]',
                glow: 'hover:border-[#f59e0b]',
              },
              {
                page: 'ai_rag' as PageId,
                icon: Bot,
                tag: `${snap.pdf_count} PDF`,
                title: t.dash.cards.aiTitle,
                desc: t.dash.cards.aiDesc,
                cta: t.dash.cards.aiCta,
                status: (!snap.runtime?.has_kobold_bin || !snap.runtime?.has_python_bin)
                  ? (isEn ? 'ENGINE MISSING' : 'MOTOR EKSİK')
                  : snap.services.rag
                    ? (isEn ? 'RAG ACTIVE' : 'RAG AKTİF')
                    : t.dash.ready,
                warn: !snap.runtime?.has_kobold_bin || !snap.runtime?.has_python_bin,
                accent: 'text-[#10b981]',
                glow: 'hover:border-[#10b981]',
              },
              {
                page: 'translate' as PageId,
                icon: Languages,
                tag: 'ARGOS NMT',
                title: t.dash.cards.trTitle,
                desc: t.dash.cards.trDesc,
                cta: t.dash.cards.trCta,
                status: (!snap.runtime?.has_python_bin || !snap.runtime?.has_argos_models)
                  ? t.dash.missing
                  : snap.services.argos
                    ? t.dash.running
                    : t.dash.ready,
                warn: !snap.runtime?.has_python_bin || !snap.runtime?.has_argos_models,
                accent: 'text-[#38bdf8]',
                glow: 'hover:border-[#38bdf8]',
              },
              {
                page: 'medical_vault' as PageId,
                icon: Activity,
                tag: isEn ? 'TRIAGE' : 'ACİL TRİYAJ',
                title: t.dash.cards.medTitle,
                desc: t.dash.cards.medDesc,
                cta: t.dash.cards.medCta,
                status: t.offlineReady,
                warn: false,
                accent: 'text-[#f59e0b]',
                glow: 'hover:border-[#f59e0b]',
              },
              {
                page: 'pdf' as PageId,
                icon: FileText,
                tag: snap.runtime?.has_python_bin && snap.runtime?.has_tessdata ? 'PDF+OCR ✓' : 'PDF • OCR !',
                title: t.dash.cards.pdfTitle,
                desc: t.dash.cards.pdfDesc,
                cta: t.dash.cards.pdfCta,
                status: `${snap.pdf_count} PDF`,
                warn: !(snap.runtime?.has_python_bin && snap.runtime?.has_tessdata),
                accent: 'text-[#10b981]',
                glow: 'hover:border-[#10b981]',
              },
              {
                page: 'ops_journal' as PageId,
                icon: ClipboardList,
                tag: isEn ? 'DISK SYNC' : 'ANILAR & GÖREV',
                title: isEn ? 'Tasks, Logbook & Memory Book' : 'Görev Panosu, Günlük & Anı Kitabı',
                desc: isEn
                  ? 'Track planned, completed, and blocked disaster actions plus write daily memories — saved strictly on disk.'
                  : 'Ne yapılacaktı, ne oldu / olmadı takibi, sabit notlar ve zor günler için basılabilir anı kitabı — tamamen diskte.',
                cta: isEn ? 'Open Journal' : 'Defteri Aç',
                status: 'SIGINAK_DURUM',
                warn: false,
                accent: 'text-[#f59e0b]',
                glow: 'hover:border-[#f59e0b]',
              },
              {
                page: 'vault_explorer' as PageId,
                icon: FolderOpen,
                tag: `${snap.disk_free_gb.toFixed(0)} GB`,
                title: isEn ? 'Custom Archive, Video & Site Map' : 'Özel Arşiv, Video & Site Haritası',
                desc: isEn
                  ? 'Upload and browse custom HTML mini-sites, MP4 videos, maps, PDFs & ZIM files inside your disk.'
                  : 'Diskinizdeki boş alana eklediğiniz HTML siteler, eğitim videoları, PDF ve haritaları buradan doğrudan oynatın/açın.',
                cta: isEn ? 'Browse Disk' : 'Diski Gez',
                status: '09_OZEL_ARSIV',
                warn: false,
                accent: 'text-[#38bdf8]',
                glow: 'hover:border-[#38bdf8]',
              },
              {
                page: 'it_tools' as PageId,
                icon: Wrench,
                tag: '80+ TOOLS',
                title: isEn ? 'IT-Tools Offline Utility Suite' : 'IT-Tools Çevrimdışı Araç Kutusu',
                desc: isEn
                  ? 'Subnet CIDR, SHA-256/RSA/AES, Base64/Hex, JSON/YAML/CSV, Regex, QR & unit tools running 100% in browser.'
                  : 'Alt ağ CIDR, SHA-256/RSA/AES, Base64/Hex, JSON/YAML/CSV, Regex, QR ve birim dönüştürücüler — 0 internet.',
                cta: isEn ? 'Open Toolbox' : 'Araçları Aç',
                status: isEn ? 'EMBEDDED ✓' : 'GÖMÜLÜ ✓',
                warn: false,
                accent: 'text-[#10b981]',
                glow: 'hover:border-[#10b981]',
              },
            ].map((c) => {
              const Icon = c.icon;
              return (
                <div
                  key={c.title}
                  onClick={() => onNavigate(c.page)}
                  className={`tactical-panel cursor-pointer rounded-xl p-4 flex flex-col justify-between transition hover:-translate-y-0.5 ${c.glow}`}
                >
                  <div>
                    <div className="mb-3 flex items-center justify-between">
                      <div className="rounded-lg border border-[#334155] bg-[#070b16] p-2">
                        <Icon className={`h-4 w-4 ${c.accent}`} />
                      </div>
                      <span className="rounded border border-[#334155] bg-[#070b16] px-2 py-0.5 font-mono text-[10px] text-[#7bd0ff]">
                        {c.tag}
                      </span>
                    </div>
                    <h3 className="text-sm font-bold text-[#f8fafc]">{c.title}</h3>
                    <p className="mt-1 text-xs leading-relaxed text-[#94a3b8]">{c.desc}</p>
                  </div>
                  <div className="mt-4 flex items-center justify-between pt-2 border-t border-[#1e293b]">
                    <span className={`font-mono text-[10px] ${c.warn ? 'text-[#fbbf24]' : 'text-[#56e5a9]'}`}>{c.status}</span>
                    <span className="rounded-md border border-[#334155] bg-[#162036] px-2.5 py-1 text-[11px] font-semibold text-[#f8fafc]">
                      {c.cta}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>

          {/* 9 New Pro Field, Diagnostic, Community & Voice Quick-Launch Strip */}
          <div className="tactical-panel rounded-xl p-4 space-y-2.5 border-l-4 border-l-[#10b981]">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-xs font-bold uppercase tracking-wider text-[#56e5a9]">
                {isEn ? 'All 9 Offline Pro Modules (Direct 1-Click Access)' : '9 Yeni Saha, Belge, Klonlama, Sesli AI & Topluluk Modülü (Hızlı Erişim)'}
              </div>
              <span className="font-mono text-[10px] text-[#94a3b8]">100% ÇEVRİMDIŞI</span>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 text-xs">
              {([
                { page: 'handsfree' as PageId, icon: Mic, label: isEn ? '1. Hands-Free Voice AI' : '1. Eller Serbest Sesli Sohbet' },
                { page: 'smart_plan' as PageId, icon: Download, label: isEn ? '2. Smart Plan & .torrent' : '2. Akıllı Planlayıcı & .torrent' },
                { page: 'disk_clone' as PageId, icon: Copy, label: isEn ? '3. USB Clone & Signed Update' : '3. Disk Klonlama & İmza Güncelle' },
                { page: 'kiosk_a11y' as PageId, icon: Eye, label: isEn ? '4. Accessibility & Kiosk PIN' : '4. Erişilebilirlik & Kiosk PIN' },
                { page: 'map_journal' as PageId, icon: Compass, label: isEn ? '5. Map Field Journal / GPX' : '5. Harita Saha Günlüğü & Kroki' },
                { page: 'doc_studio' as PageId, icon: FileCheck2, label: isEn ? '6. Doc & Petition PDF Studio' : '6. Belge & Tutanak Stüdyosu' },
                { page: 'family_card' as PageId, icon: QrCode, label: isEn ? '7. Family Disaster QR Card' : '7. Aile Afet Kartı & QR Baskı' },
                { page: 'diag_report' as PageId, icon: FileCheck2, label: isEn ? '8. Library Diagnostics (PDF)' : '8. Yerel Teşhis Raporu (PDF)' },
                { page: 'community_board' as PageId, icon: Users, label: isEn ? '9. LAN Community Board (/pano)' : '9. Topluluk Paylaşım Panosu' },
              ]).map((m) => {
                const Icon = m.icon;
                return (
                  <button
                    key={m.page}
                    type="button"
                    onClick={() => onNavigate(m.page)}
                    className="flex items-center gap-2 rounded-lg border border-[#334155] bg-[#070b16] px-2.5 py-2 text-left font-semibold text-[#e2e8f0] hover:border-[#f59e0b] hover:text-[#ffc174] transition"
                  >
                    <Icon className="h-3.5 w-3.5 shrink-0 text-[#38bdf8]" />
                    <span className="truncate">{m.label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Engine Self-Test & Eco / Battery Saver Control Panel (PH0-T04) */}
          <div className="tactical-panel rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                {snap.power?.eco_active ? (
                  <BatteryLow className="h-4 w-4 text-[#f59e0b]" />
                ) : (
                  <BatteryCharging className="h-4 w-4 text-[#10b981]" />
                )}
                <span className="text-xs font-bold uppercase tracking-wider text-[#f8fafc]">
                  {isEn ? 'Engine Self-Test & Eco Power Guard' : 'Motor Öz-Teşhis (Self-Test) & Eco Pil Tasarrufu'}
                </span>
                {snap.power && (
                  <span className={`rounded border px-2 py-0.5 font-mono text-[10px] ${
                    snap.power.eco_active
                      ? 'border-[#f59e0b]/50 bg-[#f59e0b]/15 text-[#ffc174]'
                      : 'border-[#10b981]/40 bg-[#10b981]/10 text-[#56e5a9]'
                  }`}>
                    {snap.power.has_battery
                      ? `${snap.power.battery_pct ?? '?'}% ${snap.power.on_ac ? 'AC' : isEn ? 'BAT' : 'PİL'}${snap.power.simulated ? ' (SIM)' : ''}`
                      : (isEn ? 'AC Desktop' : 'AC Masaüstü')}
                    {' • '}
                    {snap.power.eco_active ? (isEn ? 'ECO ACTIVE' : 'ECO AKTİF') : (isEn ? 'FULL POWER' : 'TAM GÜÇ')}
                  </span>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                {(['auto', 'on', 'off'] as const).map((m) => (
                  <button
                    key={m}
                    disabled={ecoBusy}
                    onClick={() => applyEco({ eco_mode: m })}
                    className={`rounded border px-2 py-1 font-mono text-[10px] font-semibold transition ${
                      (snap.power?.eco_mode || 'auto') === m
                        ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'
                        : 'border-[#334155] bg-[#070b16] text-[#cbd5e1] hover:border-[#38bdf8]'
                    }`}
                  >
                    {m === 'auto'
                      ? (isEn ? `Auto (<${snap.power?.eco_threshold_pct ?? 25}%)` : `Oto (<%${snap.power?.eco_threshold_pct ?? 25})`)
                      : m === 'on'
                        ? (isEn ? 'Eco On' : 'Eco Açık')
                        : (isEn ? 'Eco Off' : 'Eco Kapalı')}
                  </button>
                ))}
                <button
                  disabled={ecoBusy}
                  onClick={() =>
                    snap.power?.simulated
                      ? applyEco({ clear_simulation: true })
                      : applyEco({ eco_mode: 'auto', simulated_pct: 18, simulated_on_ac: false })
                  }
                  className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-2 py-1 font-mono text-[10px] text-[#7bd0ff] hover:bg-[#38bdf8]/20"
                >
                  <Zap className="inline h-3 w-3 mr-0.5" />
                  {snap.power?.simulated
                    ? (isEn ? 'Clear Sim' : 'Sim. Sıfırla')
                    : (isEn ? 'Sim 18% Bat' : '%18 Pil Testi')}
                </button>
                <button
                  disabled={selfBusy}
                  onClick={runSelfTest}
                  className="rounded border border-[#10b981]/60 bg-[#10b981]/20 px-3 py-1 text-xs font-bold text-[#56e5a9] hover:bg-[#10b981] hover:text-[#0b1120] disabled:opacity-50"
                >
                  <HeartPulse className={`inline h-3.5 w-3.5 mr-1 ${selfBusy ? 'animate-pulse' : ''}`} />
                  {selfBusy ? (isEn ? 'Probing...' : 'Test Ediliyor...') : (isEn ? 'Run Self-Test' : 'Motorları Test Et')}
                </button>
              </div>
            </div>

            {snap.power?.eco_active && (
              <div className="rounded border border-[#f59e0b]/45 bg-[#f59e0b]/10 px-3 py-2 text-[11px] text-[#ffc174]">
                {isEn
                  ? 'Eco Battery Mode is sleeping KoboldCpp AI, RAG indexer & bulk OCR while keeping Kiwix Encyclopedia, Offline Map, Medical Triage & IT-Tools running.'
                  : 'Eco Pil Tasarruf Modu aktif: Ağır LLM (KoboldCpp), RAG ve toplu OCR uyutuldu; temel Kiwix, Harita, Tıbbi Triyaj ve IT-Tools kesintisiz açık.'}
              </div>
            )}

            {selfTest && (
              <div className="space-y-2 pt-1">
                <div className="flex items-center justify-between text-[11px] font-mono text-[#94a3b8]">
                  <span>
                    {isEn ? 'Probe Summary' : 'Teşhis Özeti'}:{' '}
                    <b className="text-[#56e5a9]">{selfTest.passed} PASS</b> •{' '}
                    <b className="text-[#ffc174]">{selfTest.warned} WARN</b> •{' '}
                    <b className="text-[#fca5a5]">{selfTest.failed} FAIL</b>
                  </span>
                  <span>{selfTest.elapsed_ms} ms</span>
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  {selfTest.checks.map((ck) => (
                    <div
                      key={ck.id}
                      className={`rounded border px-2.5 py-2 text-[11px] ${
                        ck.status === 'pass'
                          ? 'border-[#10b981]/35 bg-[#070b16]'
                          : ck.status === 'warn'
                            ? 'border-[#f59e0b]/35 bg-[#070b16]'
                            : 'border-[#ef4444]/50 bg-[#7f1d1d]/15'
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2 font-bold">
                        <span className="flex items-center gap-1.5 text-[#f8fafc]">
                          {ck.status === 'pass' ? (
                            <CheckCircle2 className="h-3.5 w-3.5 text-[#56e5a9]" />
                          ) : (
                            <AlertTriangle className={`h-3.5 w-3.5 ${ck.status === 'warn' ? 'text-[#f59e0b]' : 'text-[#ef4444]'}`} />
                          )}
                          {ck.label}
                        </span>
                        <span className="font-mono text-[10px] text-[#7bd0ff]">{ck.latency_ms}ms</span>
                      </div>
                      <div className="mt-1 text-[10px] text-[#94a3b8] leading-snug">{ck.detail}</div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Right Column: LAN QR & Setup + Android APKs */}
        <div className="space-y-4 lg:col-span-4">
          <div className="tactical-panel rounded-xl p-4 space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
                <QrCode className="h-4 w-4 text-[#38bdf8]" />
                <span>{t.dash.lanTitle}</span>
              </div>
              <button
                onClick={onToggleLan}
                className={`rounded-md px-2.5 py-1 font-mono text-[11px] font-bold border ${
                  snap.lan_enabled
                    ? 'border-[#10b981] bg-[#10b981]/15 text-[#56e5a9]'
                    : 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'
                }`}
              >
                {snap.lan_enabled ? t.dash.lanOn : t.dash.lanOpen}
              </button>
            </div>
            <div className="flex justify-center py-1">
              <QrCanvas value={qrUrl} size={148} />
            </div>
            <div className="rounded-lg border border-[#1e293b] bg-[#070b16] p-2 font-mono text-xs text-center text-[#7bd0ff]">
              {snap.lan_enabled
                ? qrUrl
                : `${isEn ? 'Local Only' : 'Yalnız Yerel'}: 127.0.0.1:${snap.http_port}`}
            </div>
            <button onClick={() => onNavigate('lan_mesh')} className="w-full rounded-lg border border-[#334155] bg-[#070b16] py-1.5 text-xs font-semibold text-[#e2e8f0] hover:border-[#38bdf8]">
              <Wifi className="inline h-3.5 w-3.5 mr-1 text-[#38bdf8]" />{t.dash.lanPage}
            </button>
          </div>

          {/* 1-Click Offline Wi-Fi Hotspot & Captive Portal (PH1-T01) */}
          <div className="tactical-panel rounded-xl p-4 space-y-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
                <Radio className="h-4 w-4 text-[#f59e0b]" />
                <span>{isEn ? '1-Click Wi-Fi Hotspot & Portal' : 'Tek-Tık Wi-Fi Hotspot (AP)'}</span>
              </div>
              <span className={`rounded border px-2 py-0.5 font-mono text-[10px] ${
                hotspotStatus?.active
                  ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]'
                  : hotspotStatus?.supported
                    ? 'border-[#38bdf8]/40 bg-[#38bdf8]/10 text-[#7bd0ff]'
                    : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'
              }`}>
                {hotspotStatus?.active
                  ? (hotspotStatus.simulated ? 'AP SIM ✓' : 'AP AÇIK ✓')
                  : (hotspotStatus?.driver_tool || (isEn ? 'Probe' : 'Hazır'))}
              </span>
            </div>

            <div className="flex items-center gap-1.5">
              {hotspotStatus?.active ? (
                <button
                  disabled={hsBusy}
                  onClick={stopHotspot}
                  className="flex-1 rounded bg-[#ef4444] py-1.5 px-3 text-xs font-bold text-white hover:bg-[#dc2626] disabled:opacity-50"
                >
                  {isEn ? 'Stop Hotspot' : 'Hotspot Durdur'}
                </button>
              ) : (
                <button
                  disabled={hsBusy}
                  onClick={() => startHotspot(false)}
                  className="flex-1 rounded bg-[#10b981] py-1.5 px-3 text-xs font-bold text-[#0b1120] hover:bg-[#34d399] disabled:opacity-50"
                >
                  {hsBusy ? '...' : (isEn ? 'Start Wi-Fi AP' : 'Wi-Fi AP Başlat')}
                </button>
              )}
              <button
                onClick={() => setHsConfigOpen((v) => !v)}
                className={`rounded border px-2.5 py-1.5 text-[10px] font-semibold transition ${
                  hsConfigOpen ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] bg-[#070b16] text-[#cbd5e1] hover:border-[#38bdf8]'
                }`}
              >
                {hsConfigOpen ? (isEn ? 'Hide Setup' : 'Gizle') : (isEn ? 'SSID & QR' : 'Ayar / QR')}
              </button>
            </div>

            {hsMsg && (
              <div className={`rounded border p-2 text-[11px] ${
                hotspotStatus?.active
                  ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#56e5a9]'
                  : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'
              }`}>
                {hsMsg}
              </div>
            )}

            {(hsConfigOpen || hotspotStatus?.active) && (
              <div className="space-y-2 border-t border-[#1e293b] pt-2.5">
                <div className="grid grid-cols-2 gap-1.5 text-[11px]">
                  <input
                    value={hsSsid}
                    onChange={(e) => setHsSsid(e.target.value)}
                    placeholder="SSID"
                    className="rounded border border-[#334155] bg-[#070b16] px-2 py-1 font-mono text-[#f8fafc]"
                  />
                  <input
                    value={hsPass}
                    onChange={(e) => setHsPass(e.target.value)}
                    placeholder={isEn ? 'WPA2 key (8+)' : 'WPA2 şifre (8+)'}
                    className="rounded border border-[#334155] bg-[#070b16] px-2 py-1 font-mono text-[#7bd0ff]"
                  />
                </div>
                <div className="flex items-center justify-between gap-2 text-[10px]">
                  <select
                    value={hsBand}
                    onChange={(e) => setHsBand(e.target.value === 'a' ? 'a' : 'bg')}
                    className="rounded border border-[#334155] bg-[#070b16] px-2 py-1 font-mono text-[#cbd5e1]"
                  >
                    <option value="bg">{isEn ? '2.4 GHz (Wide)' : '2.4 GHz (Geniş)'}</option>
                    <option value="a">{isEn ? '5 GHz (Fast)' : '5 GHz (Hızlı)'}</option>
                  </select>
                  <button
                    onClick={() => setHsGuideOpen((v) => !v)}
                    className="rounded border border-[#334155] bg-[#070b16] px-2 py-1 text-[#94a3b8] hover:text-[#f8fafc]"
                  >
                    {isEn ? 'Troubleshooting' : 'Kılavuz'}
                  </button>
                </div>

                {hotspotStatus && (
                  <div className="grid grid-cols-2 gap-2 rounded border border-[#1e293b] bg-[#070b16] p-2 text-center text-[10px]">
                    <div className="flex flex-col items-center space-y-1">
                      <span className="font-bold text-[#f59e0b]">{isEn ? '1. Wi-Fi QR' : '1. Wi-Fi QR'}</span>
                      <QrCanvas value={hotspotStatus.wifi_qr_payload} size={88} />
                      <span className="font-mono text-[#94a3b8] truncate max-w-full">{hsSsid}</span>
                    </div>
                    <div className="flex flex-col items-center space-y-1">
                      <span className="font-bold text-[#7bd0ff]">{isEn ? '2. Portal QR' : '2. Portal QR'}</span>
                      <QrCanvas value={hotspotStatus.portal_qr_payload || qrUrl} size={88} />
                      <span className="font-mono text-[#56e5a9] truncate max-w-full">
                        {hotspotStatus.active_ip ? `${hotspotStatus.active_ip}:${snap.http_port}` : hotspotStatus.captive_domain}
                      </span>
                    </div>
                  </div>
                )}

                {(hsGuideOpen || (hotspotStatus?.fallback_reason && !hotspotStatus.active)) && hotspotStatus && (
                  <div className="rounded border border-[#f59e0b]/35 bg-[#070b16] p-2.5 space-y-1 text-[10px] text-[#cbd5e1] leading-relaxed">
                    {hotspotStatus.fallback_reason && (
                      <div className="font-semibold text-[#ffc174]">{hotspotStatus.fallback_reason}</div>
                    )}
                    {hotspotStatus.troubleshooting_steps.map((st, idx) => (
                      <div key={idx} className="text-[#94a3b8]">{st}</div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>

          <div className="tactical-panel rounded-xl p-4 space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold uppercase tracking-wider text-[#94a3b8]">{t.dash.packTitle}</span>
              <Download className="h-3.5 w-3.5 text-[#f59e0b]" />
            </div>
            {snap.runtime?.kit_tier && (
              <div className={`rounded border px-2.5 py-1 font-mono text-[10px] flex items-center justify-between ${
                snap.runtime.kit_completed
                  ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#56e5a9]'
                  : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'
              }`}>
                <span>
                  {snap.runtime.kit_tier.toUpperCase()} {(snap.runtime.kit_lang || 'both').toUpperCase()}
                  {snap.runtime.kit_inferred ? (isEn ? ' (Detected)' : ' (Algılandı)') : ''}
                </span>
                <span>
                  {snap.runtime.kit_completed ? (isEn ? 'SEALED ✓' : 'MÜHÜRLÜ ✓') : (isEn ? 'INCOMPLETE' : 'EKSİK VAR')}
                </span>
              </div>
            )}
            <p className="text-xs text-[#94a3b8]">{t.dash.packDesc}</p>
            <button
              onClick={() => onNavigate('setup')}
              className="w-full rounded-lg bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
            >
              {t.dash.packBtn}
            </button>
          </div>

          <div className="tactical-panel rounded-xl p-4 space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold uppercase tracking-wider text-[#94a3b8]">Android APK ({snap.apks.length})</span>
              <Shield className="h-3.5 w-3.5 text-[#10b981]" />
            </div>
            <div className="flex flex-wrap gap-1.5">
              {snap.apks.slice(0, 3).map((a) => (
                <a
                  key={a}
                  href={`/apk/${encodeURIComponent(a)}`}
                  download={a}
                  className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#070b16] px-2 py-1 text-[11px] text-[#e2e8f0] hover:border-[#f59e0b] hover:text-[#ffc174]"
                  title={a}
                >
                  <span className="max-w-[130px] truncate">{a}</span>
                </a>
              ))}
            </div>
            <button
              onClick={() => onNavigate('diag_report')}
              className="w-full rounded-lg border border-[#334155] bg-[#070b16] py-1.5 text-xs font-semibold text-[#cbd5e1] hover:border-[#f59e0b]"
            >
              {isEn ? 'Plug & Check Disk Diagnostics (PDF) →' : 'Diski Tak & Kontrol Et (Teşhis Raporu PDF) →'}
            </button>
            <div className="grid grid-cols-2 gap-1.5 pt-1">
              <button
                onClick={() => onNavigate('community_board')}
                className="rounded border border-[#38bdf8]/40 bg-[#0b1120] py-1 text-[10px] font-bold text-[#7bd0ff] hover:border-[#38bdf8]"
              >
                📢 {isEn ? 'LAN Board' : 'Topluluk Panosu'}
              </button>
              <button
                onClick={() => onNavigate('doc_studio')}
                className="rounded border border-[#10b981]/40 bg-[#0b1120] py-1 text-[10px] font-bold text-[#56e5a9] hover:border-[#10b981]"
              >
                📝 {isEn ? 'Doc Studio' : 'Tutanak Stüdyosu'}
              </button>
            </div>
          </div>

          {(() => {
            const sum = computeLogisticsBudget(logisticsState.household, logisticsState.items);
            return (
              <div className="tactical-panel rounded-xl p-4 space-y-2 border-l-4 border-l-[#38bdf8]">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-bold uppercase tracking-wider text-[#94a3b8]">
                    {isEn ? 'Shelter Rations Autonomy' : 'Sığınak Stok & Özerklik Bütçesi'}
                  </span>
                  <span className="font-mono text-xs font-bold text-[#7bd0ff]">{sum.overallSurvivalDays}g</span>
                </div>
                <div className="grid grid-cols-3 gap-1.5 text-center font-mono text-[11px]">
                  <div className="rounded bg-[#070b16] p-1.5">
                    <div className="text-[#94a3b8] text-[9px]">{isEn ? 'WATER' : 'SU'}</div>
                    <div className="font-bold text-[#38bdf8]">{sum.waterDaysLeft}g</div>
                  </div>
                  <div className="rounded bg-[#070b16] p-1.5">
                    <div className="text-[#94a3b8] text-[9px]">{isEn ? 'FOOD' : 'GIDA'}</div>
                    <div className="font-bold text-[#56e5a9]">{sum.foodDaysLeft}g</div>
                  </div>
                  <div className="rounded bg-[#070b16] p-1.5">
                    <div className="text-[#94a3b8] text-[9px]">{isEn ? 'POWER' : 'PİL'}</div>
                    <div className="font-bold text-[#c4b5fd]">{sum.batteryDaysLeft === null ? '∞' : `${sum.batteryDaysLeft}g`}</div>
                  </div>
                </div>
                <button
                  onClick={() => onOpenDisasterTab ? onOpenDisasterTab('logistics') : onNavigate('disaster_ops')}
                  className="w-full rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/10 py-1.5 text-xs font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/20"
                >
                  {isEn ? 'Manage Rations & Energy →' : 'Erzak & Enerji Bütçesini Yönet →'}
                </button>
              </div>
            );
          })()}
        </div>
      </div>
    </div>
  );
}
