import { useEffect, useRef, useState } from 'react';
import {
  Activity, AlertTriangle, BookMarked, BookOpen, Bot, CheckCircle2, ClipboardList, Compass, Copy, Cpu, Download, ExternalLink, Eye, FileCheck2, FileText,
  FolderOpen, Globe, HardDrive, Home, KeyRound, Languages, Leaf, Lock, MapPin, Menu, Mic, Minus, Moon,
  PanelLeftClose, PanelLeftOpen, Pill, Power, QrCode, Radio, RefreshCw, RotateCcw,
  Search, Settings, Shield, ShieldAlert, Square, Sun, Users, Wifi, Wrench, X
} from 'lucide-react';
import { useA11y } from '../accessibility';
import { useLang } from '../i18n';
import { useTheme } from '../theme';
import type { DownloadTask, LanAuthInfo, PageId, SystemSnapshot } from '../types';

declare global {
  interface Window {
    ipc?: { postMessage: (msg: string) => void };
  }
}

function sendWinCmd(action: 'drag' | 'minimize' | 'maximize' | 'close') {
  try {
    if (window.ipc?.postMessage) {
      window.ipc.postMessage(`win:${action}`);
      return;
    }
  } catch {}
  fetch(`/api/window/${action}`, { method: 'POST' }).catch(() => {});
}

export function Shell({
  snap,
  active,
  activeShortcutKey,
  lanInfo,
  onOpenPinModal,
  onOpenKioskUnlock,
  onRotatePin,
  onNavigate,
  onSelectShortcut,
  onOpenSplash,
  onOpenFirstRun,
  suppressAutoRepair,
  onUniversalSearch,
  onSafeEject,
  onRefresh,
  children,
}: {
  snap: SystemSnapshot;
  active: PageId;
  activeShortcutKey?: string | null;
  lanInfo?: LanAuthInfo | null;
  onOpenPinModal?: () => void;
  onOpenKioskUnlock?: () => void;
  onRotatePin?: () => void;
  onNavigate: (p: PageId) => void;
  onSelectShortcut?: (key: string, page: PageId, subTab?: string) => void;
  onOpenSplash?: () => void;
  onOpenFirstRun?: () => void;
  suppressAutoRepair?: boolean;
  onUniversalSearch: (q: string) => void;
  onSafeEject: () => void;
  onRefresh: () => Promise<void> | void;
  children: React.ReactNode;
}) {
  const { lang, setLang, t } = useLang();
  const { theme, toggleTheme } = useTheme();
  const a11y = useA11y();
  const [sidebarOpen, setSidebarOpen] = useState(() => localStorage.getItem('siginak_sidebar_open') !== '0');
  const [cmdOpen, setCmdOpen] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [cmdQ, setCmdQ] = useState('');
  const [refreshing, setRefreshing] = useState(false);
  const [tasks, setTasks] = useState<DownloadTask[]>([]);
  const [dismissedRoot, setDismissedRoot] = useState<string>('');
  const [repairStarting, setRepairStarting] = useState(false);
  const [repairedNotice, setRepairedNotice] = useState('');
  const [webInfo, setWebInfo] = useState<{ localUrl: string; lanUrl?: string | null; copied?: boolean } | null>(null);
  const autoTriggeredRoots = useRef<Set<string>>(new Set());
  const inDesktopWebView = typeof window !== 'undefined' && Boolean(window.ipc?.postMessage);
  const wasRepairBusyRef = useRef(false);

  const openInBrowser = async () => {
    const fallbackUrl = `${window.location.origin}/?web=1#page=${encodeURIComponent(active)}`;
    if (!inDesktopWebView) {
      const lanUrl = snap.lan_enabled && snap.lan_ip && snap.lan_ip !== '127.0.0.1'
        ? `http://${snap.lan_ip}:${snap.http_port}/?web=1#page=${encodeURIComponent(active)}`
        : null;
      setWebInfo((prev) => (prev ? null : { localUrl: fallbackUrl, lanUrl }));
      return;
    }
    try {
      const r = await fetch('/api/system/open-browser', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path: `/?web=1#page=${encodeURIComponent(active)}` }),
      });
      const j = await r.json().catch(() => null);
      if (r.ok && j?.ok) {
        setWebInfo({ localUrl: j.local_url || fallbackUrl, lanUrl: j.lan_url || null });
        return;
      }
    } catch {}
    try { window.open(fallbackUrl, '_blank', 'noopener'); } catch {}
    setWebInfo({ localUrl: fallbackUrl, lanUrl: null });
  };

  const missingRuntimeIds = snap.runtime?.missing_runtime_ids || [];
  const runtimeTrackSet = new Set([
    'runtime_kiwix', 'runtime_koboldcpp', 'runtime_python_ocr_argos',
    'tr_argos', 'ocr_tessdata_pack', 'map_tr_web_atlas',
    'ai_whisper_small_q5_1', 'ai_piper_tr', 'ai_piper_en',
  ]);
  const repairTasks = tasks.filter((tk) => runtimeTrackSet.has(tk.id));
  const repairBusy = repairTasks.some((tk) => tk.status === 'queued' || tk.status === 'downloading' || tk.status === 'verifying');
  const repairErrs = repairTasks.filter((tk) => tk.status === 'error');

  const runtimeLabel = (id: string) => {
    const en = lang === 'en';
    switch (id) {
      case 'runtime_kiwix': return en ? 'Kiwix ZIM Server (Linux+Win)' : 'Kiwix ZIM Sunucusu (Linux+Win)';
      case 'runtime_koboldcpp': return en ? 'KoboldCpp AI Engine (Linux+Win)' : 'KoboldCpp Yapay Zeka Motoru (Linux+Win)';
      case 'runtime_python_ocr_argos': return en ? 'Portable Python 3.12 + OCR/Translate' : 'Taşınabilir Python 3.12 + OCR/Çeviri';
      case 'tr_argos': return en ? 'Argos EN↔TR Models' : 'Argos EN↔TR Çeviri Modelleri';
      case 'ocr_tessdata_pack': return en ? 'OCR Language Pack (Tessdata)' : 'OCR Dil Paketleri (Tessdata)';
      case 'map_tr_web_atlas': return en ? 'Turkey Offline Atlas & 207K POI' : 'Türkiye Çevrimdışı Harita Atlası & 207K POI';
      case 'ai_whisper_small_q5_1': return en ? 'Whisper Small Q5_1 Offline STT' : 'Whisper Çevrimdışı Ses Algılama (STT)';
      case 'ai_piper_tr': return en ? 'Piper TTS Turkish Voice Pack' : 'Piper Türkçe Doğal Ses Paketi (TTS)';
      case 'ai_piper_en': return en ? 'Piper TTS English Voice Pack' : 'Piper İngilizce Doğal Ses Paketi (TTS)';
      default: return id;
    }
  };

  const triggerRepairMissing = async (includeKit = false) => {
    if (repairStarting) return;
    setRepairStarting(true);
    try {
      const r = await fetch('/api/disk/repair-missing', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ include_kit: includeKit }),
      });
      const j = await r.json();
      if (j?.started?.length) {
        wasRepairBusyRef.current = true;
      }
      const dr = await fetch('/api/downloads');
      const dj = await dr.json();
      if (Array.isArray(dj?.tasks)) setTasks(dj.tasks);
    } catch {}
    setRepairStarting(false);
  };

  useEffect(() => {
    const needPoll = missingRuntimeIds.length > 0 || repairBusy;
    if (!needPoll) {
      if (wasRepairBusyRef.current) {
        wasRepairBusyRef.current = false;
        setRepairedNotice(
          lang === 'en'
            ? 'Offline engines installed & started automatically! Existing disk archives preserved.'
            : 'Eksik çevrimdışı motorlar kuruldu ve servisler otomatik başlatıldı! Mevcut arşivinize dokunulmadı.'
        );
        onRefresh();
      }
      return;
    }
    let alive = true;
    const poll = async () => {
      try {
        const r = await fetch('/api/downloads');
        const j = await r.json();
        if (alive && Array.isArray(j?.tasks)) {
          const list: DownloadTask[] = j.tasks;
          setTasks(list);
          const anyBusy = list.some((tk) => runtimeTrackSet.has(tk.id) && (tk.status === 'queued' || tk.status === 'downloading' || tk.status === 'verifying'));
          if (anyBusy) {
            wasRepairBusyRef.current = true;
          } else if (wasRepairBusyRef.current) {
            wasRepairBusyRef.current = false;
            await onRefresh();
            setRepairedNotice(
              lang === 'en'
                ? 'Offline engines installed & started automatically! Existing disk archives preserved.'
                : 'Eksik çevrimdışı motorlar kuruldu ve servisler otomatik başlatıldı! Mevcut arşivinize dokunulmadı.'
            );
          }
        }
      } catch {}
    };
    poll();
    const id = setInterval(poll, 1400);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [snap.usb_root, missingRuntimeIds.length, repairBusy, lang]);

  useEffect(() => {
    if (!snap.usb_found || !snap.auto_repair_runtimes || suppressAutoRepair) return;
    if (missingRuntimeIds.length === 0) return;
    const key = snap.usb_root;
    if (autoTriggeredRoots.current.has(key)) return;
    autoTriggeredRoots.current.add(key);
    triggerRepairMissing(false);
  }, [snap.usb_root, snap.usb_found, snap.auto_repair_runtimes, suppressAutoRepair, missingRuntimeIds.length]);

  type NavItem = { key: string; id: PageId; label: string; short: string; icon: any; hot?: boolean };
  const isEn = lang === 'en';
  const isKiosk = Boolean(snap.kiosk_enabled);
  const RAW_NAV_GROUPS: { title: string; items: NavItem[] }[] = [
    {
      title: isEn ? 'Command & Map' : 'Komuta & Harita',
      items: [
        { key: 'dashboard', id: 'dashboard', label: t.nav.dashboard, short: t.navShort.dashboard, icon: Home },
        { key: 'disaster_ops', id: 'disaster_ops', label: t.nav.disaster_ops, short: t.navShort.disaster_ops, icon: ShieldAlert, hot: true },
        { key: 'map', id: 'map', label: t.nav.map, short: t.navShort.map, icon: MapPin },
        { key: 'map_journal', id: 'map_journal', label: t.nav.map_journal, short: t.navShort.map_journal, icon: Compass },
        { key: 'ops_journal', id: 'ops_journal', label: t.nav.ops_journal, short: t.navShort.ops_journal, icon: ClipboardList },
        { key: 'doc_studio', id: 'doc_studio', label: t.nav.doc_studio, short: t.navShort.doc_studio, icon: FileCheck2 },
      ],
    },
    {
      title: isEn ? 'Knowledge & AI' : 'Bilgi & Yapay Zeka',
      items: [
        { key: 'search_kiwix', id: 'search_kiwix', label: t.nav.search_kiwix, short: t.navShort.search_kiwix, icon: BookOpen },
        { key: 'ai_rag', id: 'ai_rag', label: t.nav.ai_rag, short: t.navShort.ai_rag, icon: Bot },
        { key: 'handsfree', id: 'handsfree', label: t.nav.handsfree, short: t.navShort.handsfree, icon: Mic },
        { key: 'pdf', id: 'pdf', label: t.nav.pdf, short: t.navShort.pdf, icon: FileText },
        { key: 'translate', id: 'translate', label: t.nav.translate, short: t.navShort.translate, icon: Languages },
      ],
    },
    {
      title: isEn ? 'Radio, Medical & Nature' : 'Telsiz, Sağlık & Doğa',
      items: [
        { key: 'medical_vault', id: 'medical_vault', label: t.nav.medical_vault, short: t.navShort.medical_vault, icon: Activity },
        { key: 'family_card', id: 'family_card', label: t.nav.family_card, short: t.navShort.family_card, icon: QrCode },
        { key: 'pills_barcode', id: 'pills_barcode', label: t.nav.pills_barcode, short: t.navShort.pills_barcode, icon: Pill },
        { key: 'flora_fungi', id: 'flora_fungi', label: t.nav.flora_fungi, short: t.navShort.flora_fungi, icon: Leaf },
        { key: 'morse_sos', id: 'morse_sos', label: t.nav.morse_sos, short: t.navShort.morse_sos, icon: Compass },
        { key: 'sdr_aprs', id: 'sdr_aprs', label: t.nav.sdr_aprs, short: t.navShort.sdr_aprs, icon: Radio },
        { key: 'rf_lab', id: 'rf_lab', label: t.nav.rf_lab, short: t.navShort.rf_lab, icon: Cpu },
      ],
    },
    {
      title: isEn ? 'Tools, LAN & Storage' : 'Araç, Ağ & Sistem',
      items: [
        { key: 'it_tools', id: 'it_tools', label: t.nav.it_tools, short: t.navShort.it_tools, icon: Wrench },
        { key: 'lan_mesh', id: 'lan_mesh', label: t.nav.lan_mesh, short: t.navShort.lan_mesh, icon: Wifi },
        { key: 'community_board', id: 'community_board', label: t.nav.community_board, short: t.navShort.community_board, icon: Users },
        { key: 'vault_explorer', id: 'vault_explorer', label: t.nav.vault_explorer, short: t.navShort.vault_explorer, icon: FolderOpen },
        { key: 'setup', id: 'setup', label: t.nav.setup, short: t.navShort.setup, icon: Download },
        { key: 'smart_plan', id: 'smart_plan', label: t.nav.smart_plan, short: t.navShort.smart_plan, icon: Download },
        { key: 'disk_clone', id: 'disk_clone', label: t.nav.disk_clone, short: t.navShort.disk_clone, icon: Copy },
        { key: 'diag_report', id: 'diag_report', label: t.nav.diag_report, short: t.navShort.diag_report, icon: FileCheck2 },
        { key: 'android_settings', id: 'android_settings', label: t.nav.android_settings, short: t.navShort.android_settings, icon: Settings },
        { key: 'kiosk_a11y', id: 'kiosk_a11y', label: t.nav.kiosk_a11y, short: t.navShort.kiosk_a11y, icon: Eye },
        { key: 'credits', id: 'credits', label: t.nav.credits, short: t.navShort.credits, icon: BookMarked },
      ],
    },
  ];
  const NAV_GROUPS: { title: string; items: NavItem[] }[] = isKiosk ? [
    {
      title: isEn ? 'Kiosk Library Mode' : 'Kiosk Kütüphane & Okul Modu',
      items: [
        { key: 'search_kiwix', id: 'search_kiwix', label: t.nav.search_kiwix, short: t.navShort.search_kiwix, icon: BookOpen },
        { key: 'pdf', id: 'pdf', label: t.nav.pdf, short: t.navShort.pdf, icon: FileText },
        { key: 'translate', id: 'translate', label: t.nav.translate, short: t.navShort.translate, icon: Languages },
      ],
    },
  ] : RAW_NAV_GROUPS;
  const NAV_ITEMS = NAV_GROUPS.flatMap((g) => g.items);
  const isItemActive = (item: NavItem) => active === item.id || (Boolean(activeShortcutKey) && activeShortcutKey === item.key && active === item.id);
  const handleNavClick = (item: NavItem) => {
    onSelectShortcut?.(item.key, item.id);
    onNavigate(item.id);
  };

  const toggleSidebar = () => {
    setSidebarOpen((prev) => {
      const next = !prev;
      localStorage.setItem('siginak_sidebar_open', next ? '1' : '0');
      return next;
    });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCmdOpen((v) => !v);
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        toggleSidebar();
      }
      if (e.key === 'Escape') setCmdOpen(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const isFrameless = snap.window_mode === 'frameless';

  return (
    <div className="flex h-screen overflow-hidden bg-[#0b1120] text-[#dde2f8]">
      {/* Desktop Left Nav Rail */}
      {sidebarOpen && (
      <aside
        onMouseDown={(e) => {
          if (isFrameless && inDesktopWebView && e.button === 0 && (e.target as HTMLElement).closest('button,input,a') === null && e.clientY < 64) {
            sendWinCmd('drag');
          }
        }}
        className="hidden w-60 shrink-0 flex-col border-r border-[#1e293b] bg-[#070d1b] md:flex"
      >
        <div className="flex items-center gap-2.5 border-b border-[#1e293b] px-4 py-3.5 select-none shrink-0">
          <div className="rounded-lg border border-[#f59e0b]/40 bg-[#f59e0b]/15 p-1.5">
            <Shield className="h-5 w-5 text-[#f59e0b]" />
          </div>
          <div className="min-w-0">
            <div className="text-sm font-bold tracking-tight text-[#f8fafc]">{t.brand}</div>
            <div className="truncate text-[11px] text-[#94a3b8]">{t.brandSub}</div>
          </div>
        </div>

        <nav className="flex-1 overflow-y-auto px-2.5 py-3 space-y-4">
          {NAV_GROUPS.map((grp) => (
            <div key={grp.title} className="space-y-1">
              <div className="px-2.5 text-[10px] font-bold uppercase tracking-wider text-[#64748b]">
                {grp.title}
              </div>
              {grp.items.map((item) => {
                const Icon = item.icon;
                const isAct = isItemActive(item);
                return (
                  <button
                    key={item.key}
                    onClick={() => handleNavClick(item)}
                    className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium transition ${
                      isAct
                        ? 'border border-[#f59e0b]/55 bg-gradient-to-r from-[#f59e0b]/20 to-[#f59e0b]/5 font-semibold text-[#ffc174] shadow-xs'
                        : item.hot
                          ? 'border border-[#ef4444]/30 bg-[#7f1d1d]/15 text-[#fecaca] hover:border-[#ef4444]/60 hover:bg-[#7f1d1d]/30'
                          : 'border border-transparent text-[#cbd5e1] hover:bg-[#111827]/90 hover:text-[#f8fafc]'
                    }`}
                  >
                    <Icon className={`h-4 w-4 shrink-0 ${isAct ? 'text-[#f59e0b]' : item.hot ? 'text-[#ef4444]' : 'text-[#64748b]'}`} />
                    <span className="truncate">{item.label}</span>
                  </button>
                );
              })}
            </div>
          ))}
        </nav>

        <div className="shrink-0 space-y-2 border-t border-[#1e293b] bg-[#060b17] p-3 font-mono text-[10px]">
          <div className="flex justify-between text-[#94a3b8]">
            <span>RAM / CPU</span>
            <span className="text-[#7bd0ff]">{snap.free_ram_gb}/{snap.total_ram_gb}G • {snap.cpu_threads}T</span>
          </div>
          <div className="flex justify-between text-[#94a3b8]">
            <span>{t.usbFree}</span>
            <span className="text-[#56e5a9]">{snap.disk_free_gb} GiB</span>
          </div>
          {isKiosk ? (
            <button
              onClick={onOpenKioskUnlock}
              className="w-full rounded-md border border-[#f59e0b]/60 bg-[#f59e0b]/20 py-1.5 text-[11px] font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120] transition"
            >
              <Lock className="inline h-3 w-3 mr-1" />{isEn ? 'Supervisor PIN Unlock' : 'Kiosk Çıkış (Sorumlu PIN)'}
            </button>
          ) : (
            <button
              onClick={onSafeEject}
              className="w-full rounded-md border border-[#f59e0b]/40 bg-[#f59e0b]/10 py-1.5 text-[11px] font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120] transition"
            >
              <Power className="inline h-3 w-3 mr-1" />{t.usbEject}
            </button>
          )}
        </div>
      </aside>
      )}

      {/* Main Content Area */}
      <div className="flex flex-1 flex-col min-w-0 pb-16 md:pb-0">
        <header
          onMouseDown={(e) => {
            if (isFrameless && inDesktopWebView && e.button === 0 && (e.target as HTMLElement).closest('button,input,select,a') === null) {
              sendWinCmd('drag');
            }
          }}
          onDoubleClick={(e) => {
            if (isFrameless && inDesktopWebView && (e.target as HTMLElement).closest('button,input,select,a') === null) {
              sendWinCmd('maximize');
            }
          }}
          className="flex items-center justify-between gap-2 border-b border-[#1e293b] bg-[#080e1d] px-2.5 py-1.5 select-none min-w-0"
        >
          <div className="flex items-center gap-1.5 md:hidden shrink-0">
            <button
              onClick={() => setMobileMenuOpen(true)}
              aria-label={lang === 'en' ? 'Open menu' : 'Menüyü aç'}
              className="rounded border border-[#334155] bg-[#111827] p-1 text-[#cbd5e1] hover:border-[#f59e0b]"
            >
              <Menu className="h-4 w-4" />
            </button>
            <Shield className="h-4 w-4 text-[#f59e0b]" />
            <span className="font-bold text-xs text-[#f8fafc]">{t.mobileTitle}</span>
          </div>

          <button
            onClick={toggleSidebar}
            title={
              sidebarOpen
                ? (isEn ? 'Hide left navigation panel (Ctrl+B)' : 'Sol menü panelini gizle (Ctrl+B)')
                : (isEn ? 'Show left navigation panel (Ctrl+B)' : 'Sol menü panelini göster (Ctrl+B)')
            }
            className={`hidden md:inline-flex shrink-0 items-center gap-1 rounded border px-2 py-1 text-[11px] font-semibold transition ${
              sidebarOpen
                ? 'border-[#334155] bg-[#111827] text-[#cbd5e1] hover:border-[#38bdf8]'
                : 'border-[#f59e0b]/60 bg-[#f59e0b]/15 text-[#ffc174] hover:bg-[#f59e0b]/25'
            }`}
          >
            {sidebarOpen ? <PanelLeftClose className="h-3.5 w-3.5" /> : <PanelLeftOpen className="h-3.5 w-3.5" />}
            <span className="hidden xl:inline">{sidebarOpen ? (isEn ? 'Hide Panel' : 'Paneli Gizle') : (isEn ? 'Show Panel' : 'Paneli Göster')}</span>
          </button>

          <button
            onClick={() => setCmdOpen(true)}
            className="flex flex-1 min-w-[110px] max-w-xs items-center justify-between rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-xs text-[#94a3b8] hover:border-[#38bdf8]"
          >
            <span className="truncate"><Search className="inline h-3.5 w-3.5 mr-1" />{t.searchPlaceholder}</span>
            <span className="hidden xl:inline rounded border border-[#334155] px-1 py-0.5 font-mono text-[9px] ml-1.5 shrink-0">CTRL+K</span>
          </button>

          <div className="flex items-center gap-1 shrink-0 font-mono text-[10px] overflow-x-auto no-scrollbar">
            <button
              onClick={async () => {
                if (refreshing) return;
                setRefreshing(true);
                try { await onRefresh(); } finally { setTimeout(() => setRefreshing(false), 450); }
              }}
              disabled={refreshing}
              title={t.refreshTitle}
              className="flex items-center gap-1 rounded border border-[#38bdf8]/45 bg-[#38bdf8]/12 px-2 py-1 font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/25 disabled:opacity-60 transition shrink-0"
            >
              <RefreshCw className={`h-3 w-3 ${refreshing ? 'animate-spin' : ''}`} />
              <span className="hidden 2xl:inline">{t.refreshBtn}</span>
            </button>

            <button
              onClick={() => onNavigate('setup')}
              title={`${snap.usb_root} (${snap.usb_found ? t.usbDetectedShort : t.usbNotDetectedShort})`}
              className={`hidden sm:flex items-center gap-1 rounded border px-2 py-1 transition shrink-0 ${
                snap.usb_found
                  ? 'border-[#10b981]/35 bg-[#10b981]/10 text-[#56e5a9] hover:border-[#10b981]'
                  : 'border-[#f59e0b]/50 bg-[#f59e0b]/15 text-[#ffc174] hover:bg-[#f59e0b]/25'
              }`}
            >
              <HardDrive className="h-3 w-3" />
              <span className="hidden lg:inline">{snap.usb_found ? t.usbDetectedShort : t.usbNotDetectedShort}</span>
            </button>

            <button
              onClick={toggleTheme}
              className="flex items-center gap-1 rounded border border-[#334155] bg-[#111827] px-2 py-1 font-bold text-[#e2e8f0] hover:border-[#f59e0b] shrink-0"
              title={isEn ? 'Switch Light / Dark Theme' : 'Beyaz / Koyu Tema Değiştir'}
            >
              {theme === 'light' ? <Moon className="h-3 w-3 text-[#38bdf8]" /> : <Sun className="h-3 w-3 text-[#f59e0b]" />}
              <span className="hidden xl:inline">{theme === 'light' ? (isEn ? 'Dark' : 'Koyu') : (isEn ? 'Light' : 'Beyaz')}</span>
            </button>

            <button
              onClick={openInBrowser}
              className={`inline-flex items-center gap-1 rounded border px-2 py-1 font-bold transition shrink-0 ${
                inDesktopWebView
                  ? 'border-[#38bdf8]/55 bg-[#38bdf8]/15 text-[#7bd0ff] hover:bg-[#38bdf8]/30'
                  : 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9] hover:bg-[#10b981]/25'
              }`}
              title={
                inDesktopWebView
                  ? (isEn ? 'Open Sığınak Portal directly in Chrome/Edge/Firefox (great for old PCs)' : "Tarayıcıda Aç (Chrome/Firefox/Edge — Eski sistemler için ideal)")
                  : (isEn ? 'Running in Web Browser Mode — click to copy link or open new tab' : 'Web Tarayıcı Modunda Açık — bağlantıyı kopyalamak veya yeni sekmede açmak için tıklayın')
              }
            >
              <Globe className="h-3 w-3" />
              <span className="hidden sm:inline">{inDesktopWebView ? (isEn ? 'Open in Web' : "Web'de Aç") : (isEn ? 'Web Mode' : 'Web Modu')}</span>
            </button>

            {onOpenFirstRun && (
              <button
                onClick={onOpenFirstRun}
                className="inline-flex items-center gap-1 rounded border border-[#10b981]/45 bg-[#10b981]/12 px-2 py-1 font-bold text-[#6ee7b7] hover:bg-[#10b981]/25 shrink-0"
                title={isEn ? 'Open First-Time Disk Setup & Kit Selection Wizard' : 'İlk Kurulum, Disk Seçimi & Hazır Paket Sihirbazı'}
              >
                <Download className="h-3 w-3" />
                <span className="hidden md:inline">{isEn ? 'First Setup' : 'İlk Kurulum'}</span>
              </button>
            )}

            {onOpenSplash && (
              <button
                onClick={onOpenSplash}
                className="hidden lg:inline-flex items-center gap-1 rounded border border-[#334155] bg-[#111827] px-2 py-1 font-semibold text-[#cbd5e1] hover:border-[#f59e0b] shrink-0"
                title={isEn ? 'Open startup welcome screen' : 'Açılış ekranını göster'}
              >
                <Shield className="h-3 w-3 text-[#f59e0b]" />
                <span className="hidden 2xl:inline">{isEn ? 'Welcome' : 'Açılış'}</span>
              </button>
            )}

            <button
              onClick={() => {
                const nxt = a11y.fontScale === 'normal' ? 'large' : a11y.fontScale === 'large' ? 'xlarge' : 'normal';
                a11y.setFontScale(nxt);
              }}
              className="rounded border border-[#334155] bg-[#111827] px-2 py-1 font-bold text-[#e2e8f0] hover:border-[#f59e0b] shrink-0"
              title={lang === 'en' ? 'Cycle Text Size (Accessibility)' : 'Yazı Boyutunu Büyüt / Değiştir'}
            >
              A+
            </button>
            <button
              onClick={() => a11y.setHighContrast(!a11y.highContrast)}
              className={`rounded border px-2 py-1 font-bold shrink-0 ${a11y.highContrast ? 'border-[#facc15] bg-[#facc15] text-[#000000]' : 'border-[#334155] bg-[#111827] text-[#e2e8f0]'}`}
              title={lang === 'en' ? 'High Contrast Mode (Accessibility)' : 'Yüksek Kontrast Modu'}
            >
              <Eye className="inline h-3 w-3" />
            </button>
            {isKiosk && (
              <button
                onClick={onOpenKioskUnlock}
                className="rounded border border-[#f59e0b] bg-[#f59e0b]/20 px-2 py-1 font-bold text-[#ffc174] shrink-0"
              >
                <Lock className="inline h-3 w-3 mr-1" />{isEn ? 'KIOSK' : 'KİOSK'}
              </button>
            )}
            <button
              onClick={() => setLang(lang === 'tr' ? 'en' : 'tr')}
              className="rounded border border-[#334155] bg-[#111827] px-2 py-1 font-bold text-[#e2e8f0] hover:border-[#38bdf8] shrink-0"
              title="TR / EN"
            >
              {lang === 'tr' ? '🇹🇷 TR' : '🇬🇧 EN'}
            </button>

            <span
              className={`hidden sm:inline-flex items-center gap-1 rounded-md border px-2 py-1 font-semibold shrink-0 ${
                snap.lan_enabled
                  ? 'border-[#38bdf8]/40 bg-[#38bdf8]/10 text-[#7bd0ff]'
                  : 'border-[#10b981]/35 bg-[#10b981]/10 text-[#56e5a9]'
              }`}
              title={snap.lan_enabled ? `${t.offlineReady} • LAN: ${snap.lan_ip}` : t.offlineReady}
            >
              ● <span className="hidden lg:inline">{snap.lan_enabled ? `LAN ${snap.lan_ip}` : t.offlineReady}</span>
            </span>

            {lanInfo && !lanInfo.is_loopback && (
              lanInfo.unlocked ? (
                <span className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2 py-1 text-[#56e5a9] shrink-0">
                  <KeyRound className="inline h-3 w-3 mr-1" />{lang === 'en' ? 'PIN OK' : 'PIN AÇIK'}
                </span>
              ) : (
                <button
                  onClick={onOpenPinModal}
                  className="rounded border border-[#f59e0b]/60 bg-[#f59e0b]/15 px-2 py-1 font-bold text-[#ffc174] hover:bg-[#f59e0b]/25 shrink-0"
                >
                  <Lock className="inline h-3 w-3 mr-1" />{lang === 'en' ? 'PIN' : 'PIN Gir'}
                </button>
              )
            )}

            {lanInfo?.is_loopback && snap.lan_enabled && lanInfo.pin && (
              <button
                onClick={onRotatePin}
                title={lang === 'en' ? '6-digit LAN Pairing PIN (click to rotate)' : '6 haneli LAN Eşleştirme PIN (yenilemek için tıklayın)'}
                className="rounded border border-[#f59e0b]/45 bg-[#f59e0b]/10 px-2 py-1 font-bold text-[#fcd34d] hover:bg-[#f59e0b]/20 shrink-0"
              >
                <KeyRound className="inline h-3 w-3 mr-1" />PIN: {lanInfo.pin}
              </button>
            )}
          </div>

          {isFrameless && inDesktopWebView && (
            <div className="hidden md:flex shrink-0 items-center gap-0.5 border-l border-[#1e293b] pl-1.5">
              <button
                onClick={() => sendWinCmd('minimize')}
                title={t.winMin}
                className="rounded p-1 text-[#94a3b8] hover:bg-[#1e293b] hover:text-[#f8fafc]"
              >
                <Minus className="h-3.5 w-3.5" />
              </button>
              <button
                onClick={() => sendWinCmd('maximize')}
                title={t.winMax}
                className="rounded p-1 text-[#94a3b8] hover:bg-[#1e293b] hover:text-[#f8fafc]"
              >
                <Square className="h-3 w-3" />
              </button>
              <button
                onClick={() => sendWinCmd('close')}
                title={t.winClose}
                className="rounded p-1 text-[#94a3b8] hover:bg-[#93000a] hover:text-[#ffdad6]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </header>

        <main className="flex-1 p-4 md:p-6 overflow-y-auto tactical-grid-bg">
          <div className={active === 'map' ? 'w-full' : 'mx-auto w-full max-w-[1440px]'}>
          {webInfo && (
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[#38bdf8]/55 bg-[#0f172a] px-3.5 py-2.5 text-xs shadow-lg">
              <div className="flex flex-wrap items-center gap-2 min-w-0">
                <Globe className="h-4 w-4 text-[#38bdf8] shrink-0" />
                <span className="font-bold text-[#f8fafc]">
                  {inDesktopWebView
                    ? (isEn ? 'Opened in System Browser:' : 'Web Tarayıcısında Açıldı:')
                    : (isEn ? 'Web Access URLs:' : 'Web Erişim Adresi:')}
                </span>
                <a
                  href={webInfo.localUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="font-mono text-[#7bd0ff] underline break-all"
                >
                  {webInfo.localUrl}
                </a>
                {webInfo.lanUrl && (
                  <span className="font-mono text-[11px] text-[#56e5a9]">
                    • LAN: {webInfo.lanUrl}
                  </span>
                )}
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  onClick={() => {
                    navigator.clipboard?.writeText(webInfo.localUrl).catch(() => {});
                    setWebInfo({ ...webInfo, copied: true });
                  }}
                  className="rounded border border-[#334155] bg-[#1e293b] px-2.5 py-1 text-[11px] font-semibold text-[#e2e8f0] hover:border-[#38bdf8]"
                >
                  <Copy className="inline h-3 w-3 mr-1" />
                  {webInfo.copied ? (isEn ? 'Copied ✓' : 'Kopyalandı ✓') : (isEn ? 'Copy' : 'Kopyala')}
                </button>
                <a
                  href={webInfo.localUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-2.5 py-1 text-[11px] font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                >
                  <ExternalLink className="inline h-3 w-3 mr-1" />
                  {isEn ? 'New Tab' : 'Yeni Sekme'}
                </a>
                <button
                  onClick={() => setWebInfo(null)}
                  className="rounded p-1 text-[#94a3b8] hover:text-white"
                  title="Kapat"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          )}
          {snap.usb_found && (missingRuntimeIds.length > 0 || repairBusy) && dismissedRoot !== snap.usb_root && (
            <div className="mb-4 rounded-xl border border-[#f59e0b]/60 bg-gradient-to-r from-[#f59e0b]/15 via-[#111827] to-[#38bdf8]/10 p-3.5 text-xs shadow-lg">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="space-y-1.5 min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2 font-bold text-[#ffc174]">
                    <AlertTriangle className="h-4 w-4 text-[#f59e0b] shrink-0" />
                    <span>
                      {lang === 'en'
                        ? 'Existing Disk Recognized — Missing Offline Engines Detected'
                        : 'Diskteki Veriler Tanındı — Eksik Çevrimdışı Motorlar Tespit Edildi'}
                    </span>
                    <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2 py-0.5 font-mono text-[10px] text-[#56e5a9]">
                      {snap.zim_count} ZIM • {snap.pdf_count} PDF • {snap.models.length} AI
                    </span>
                    {snap.runtime?.kit_tier && (
                      <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2 py-0.5 font-mono text-[10px] text-[#7bd0ff]">
                        {snap.runtime.kit_tier.toUpperCase()} {(snap.runtime.kit_lang || 'both').toUpperCase()}
                      </span>
                    )}
                  </div>
                  <p className="text-[#cbd5e1] leading-relaxed">
                    {lang === 'en'
                      ? `Your existing files stay untouched (no full re-download). Missing (~${snap.runtime?.missing_runtime_mb || 0} MB): `
                      : `Mevcut arşiviniz korunur, baştan indirilmez. Yalnızca şu eksikler (~${snap.runtime?.missing_runtime_mb || 0} MB) kurulur: `}
                    <b className="text-[#f8fafc]">{missingRuntimeIds.map(runtimeLabel).join(' • ')}</b>
                  </p>
                  {repairTasks.length > 0 && (
                    <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2 lg:grid-cols-3 pt-1">
                      {repairTasks.map((tk) => {
                        const pct = tk.total_bytes > 0 ? Math.min(100, Math.round((tk.downloaded_bytes / tk.total_bytes) * 100)) : 0;
                        return (
                          <div key={tk.id} className="rounded border border-[#334155] bg-[#0b1120]/90 px-2.5 py-1.5 space-y-1">
                            <div className="flex items-center justify-between gap-2 text-[11px]">
                              <span className="truncate font-semibold text-[#e2e8f0]">{runtimeLabel(tk.id)}</span>
                              <span className={`font-mono text-[10px] shrink-0 ${tk.status === 'done' ? 'text-[#56e5a9]' : tk.status === 'error' ? 'text-[#ffb4ab]' : 'text-[#7bd0ff]'}`}>
                                {tk.status === 'done' ? '✓' : tk.status === 'error' ? '!' : `${pct}%`}
                              </span>
                            </div>
                            <div className="h-1 rounded bg-[#1e293b] overflow-hidden">
                              <div className={`h-full ${tk.status === 'error' ? 'bg-[#ef4444]' : tk.status === 'done' ? 'bg-[#10b981]' : 'bg-[#f59e0b]'}`} style={{ width: `${tk.status === 'done' ? 100 : pct}%` }} />
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                  {repairErrs.length > 0 && (
                    <div className="font-mono text-[10px] text-[#ffb4ab]">
                      {repairErrs[0].error || (lang === 'en' ? 'Connection failed — retry when online.' : 'Bağlantı hatası — internet gelince Tekrar Dene butonuna basın.')}
                    </div>
                  )}
                </div>
                <div className="flex flex-wrap items-center gap-2 shrink-0">
                  <button
                    onClick={() => triggerRepairMissing(false)}
                    disabled={repairStarting || repairBusy}
                    className="rounded-lg bg-[#f59e0b] px-3 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
                  >
                    {repairErrs.length > 0 ? <RotateCcw className="inline h-3.5 w-3.5 mr-1" /> : <Download className="inline h-3.5 w-3.5 mr-1" />}
                    {repairBusy
                      ? (lang === 'en' ? 'Installing...' : 'Kuruluyor...')
                      : repairErrs.length > 0
                        ? (lang === 'en' ? 'Retry Missing' : 'Tekrar Dene')
                        : (lang === 'en' ? `Install Missing (~${snap.runtime?.missing_runtime_mb || 0} MB)` : `Eksikleri Kur (~${snap.runtime?.missing_runtime_mb || 0} MB)`)}
                  </button>
                  <button
                    onClick={() => onNavigate('setup')}
                    className="rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                  >
                    {lang === 'en' ? 'Open Setup' : 'Kuruluma Git'}
                  </button>
                  <button
                    onClick={() => setDismissedRoot(snap.usb_root)}
                    title={lang === 'en' ? 'Dismiss' : 'Gizle'}
                    className="rounded p-1 text-[#94a3b8] hover:text-[#f8fafc]"
                  >
                    <X className="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>
          )}
          {repairedNotice && (
            <div className="mb-4 flex items-center justify-between gap-2 rounded-lg border border-[#10b981]/50 bg-[#10b981]/15 px-4 py-2 text-xs text-[#56e5a9]">
              <span><CheckCircle2 className="inline h-4 w-4 mr-1.5" />{repairedNotice}</span>
              <button onClick={() => setRepairedNotice('')} className="font-bold">OK</button>
            </div>
          )}
          {children}
          </div>
        </main>
      </div>

      {/* Mobile Bottom Nav Bar */}
      <nav className="fixed bottom-0 left-0 right-0 z-40 flex justify-around border-t border-[#334155] bg-[#080e1d] py-1.5 md:hidden">
        {(['dashboard', 'map', 'search_kiwix', 'ai_rag'] as PageId[]).map((pid) => {
          const item = NAV_ITEMS.find((n) => n.id === pid)!;
          const Icon = item.icon;
          const act = active === pid;
          return (
            <button
              key={pid}
              onClick={() => onNavigate(pid)}
              className={`flex flex-col items-center gap-0.5 px-2 py-1 text-[10px] font-semibold ${act ? 'text-[#f59e0b]' : 'text-[#94a3b8]'}`}
            >
              <Icon className="h-4 w-4" />
              <span>{item.short}</span>
            </button>
          );
        })}
        <button
          onClick={() => setMobileMenuOpen(true)}
          className={`flex flex-col items-center gap-0.5 px-2 py-1 text-[10px] font-semibold ${mobileMenuOpen ? 'text-[#f59e0b]' : 'text-[#94a3b8]'}`}
        >
          <Menu className="h-4 w-4" />
          <span>{lang === 'en' ? 'All' : 'Tümü'}</span>
        </button>
      </nav>

      {/* Mobile Full Navigation Drawer */}
      {mobileMenuOpen && (
        <div className="fixed inset-0 z-50 flex md:hidden bg-[#0b1120]/80 backdrop-blur-xs">
          <div className="flex h-full w-72 max-w-[85vw] flex-col justify-between border-r border-[#334155] bg-[#080e1d] p-3">
            <div className="flex items-center justify-between border-b border-[#1e293b] pb-3">
              <div className="flex items-center gap-2">
                <Shield className="h-5 w-5 text-[#f59e0b]" />
                <div>
                  <div className="text-sm font-bold text-[#f8fafc]">{t.brand}</div>
                  <div className="text-[10px] text-[#94a3b8]">{t.brandSub}</div>
                </div>
              </div>
              <button onClick={() => setMobileMenuOpen(false)} className="rounded p-1 text-[#94a3b8] hover:text-white">
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="my-2 flex-1 space-y-3.5 overflow-y-auto pr-1">
              {NAV_GROUPS.map((grp) => (
                <div key={grp.title} className="space-y-1">
                  <div className="px-2.5 text-[10px] font-bold uppercase tracking-wider text-[#64748b]">
                    {grp.title}
                  </div>
                  {grp.items.map((item) => {
                    const Icon = item.icon;
                    const isAct = isItemActive(item);
                    return (
                      <button
                        key={item.key}
                        onClick={() => {
                          handleNavClick(item);
                          setMobileMenuOpen(false);
                        }}
                        className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-xs font-semibold transition ${
                          isAct
                            ? 'border border-[#f59e0b]/60 bg-[#f59e0b]/15 text-[#ffc174]'
                            : item.hot
                              ? 'border border-[#ef4444]/30 bg-[#7f1d1d]/15 text-[#fecaca]'
                              : 'border border-transparent text-[#cbd5e1] hover:bg-[#111827]'
                        }`}
                      >
                        <Icon className="h-4 w-4 shrink-0" />
                        <span className="truncate">{item.label}</span>
                      </button>
                    );
                  })}
                </div>
              ))}
            </div>
            <div className="space-y-2 border-t border-[#1e293b] pt-2.5 font-mono text-[10px]">
              <div className="flex justify-between text-[#94a3b8]">
                <span>RAM / CPU</span>
                <span className="text-[#7bd0ff]">{snap.free_ram_gb}/{snap.total_ram_gb}G • {snap.cpu_threads}T</span>
              </div>
              <div className="flex justify-between text-[#94a3b8]">
                <span>{t.usbFree}</span>
                <span className="text-[#56e5a9]">{snap.disk_free_gb} GiB</span>
              </div>
              <button
                onClick={() => { setMobileMenuOpen(false); onSafeEject(); }}
                className="w-full rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 py-2 text-[11px] font-bold text-[#ffc174]"
              >
                <Power className="inline h-3 w-3 mr-1" />{t.usbEject}
              </button>
            </div>
          </div>
          <div className="flex-1" onClick={() => setMobileMenuOpen(false)} />
        </div>
      )}

      {/* Ctrl+K Universal Search Modal */}
      {cmdOpen && (
        <div className="fixed inset-0 z-50 flex items-start justify-center bg-[#0b1120]/80 pt-20 backdrop-blur-xs p-4">
          <div className="w-full max-w-xl rounded-lg border border-[#334155] bg-[#111827] p-4 shadow-2xl space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold text-[#f59e0b]">{t.searchModalTitle}</span>
              <button onClick={() => setCmdOpen(false)} className="text-[#94a3b8] hover:text-white"><X className="h-4 w-4" /></button>
            </div>
            <div className="flex gap-2">
              <input
                autoFocus
                value={cmdQ}
                onChange={(e) => setCmdQ(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && cmdQ.trim()) {
                    setCmdOpen(false);
                    onUniversalSearch(cmdQ.trim());
                  }
                }}
                placeholder={t.searchModalPlaceholder}
                className="flex-1 rounded border border-[#38bdf8] bg-[#0b1120] px-3 py-2 text-sm text-[#f8fafc]"
              />
              <button
                onClick={() => {
                  if (cmdQ.trim()) {
                    setCmdOpen(false);
                    onUniversalSearch(cmdQ.trim());
                  }
                }}
                className="rounded bg-[#f59e0b] px-4 py-2 text-xs font-bold text-[#0b1120]"
              >
                {t.searchBtn}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
