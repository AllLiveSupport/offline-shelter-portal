import { Suspense, lazy, useEffect, useRef, useState } from 'react';
import { KeyRound, ShieldAlert, X } from 'lucide-react';
import { DICT, LangContext, type Lang } from './i18n';
import { ThemeContext, type ThemeMode } from './theme';
import { A11yContext, type FontScaleMode } from './accessibility';
import { speakOfflineTts } from './components/OfflineTtsButton';
import { Shell } from './components/Shell';
import { SelectionTranslator } from './components/SelectionTranslator';
import { WelcomeSplash } from './components/WelcomeSplash';
import { FirstRunGuide, firstRunDoneKey } from './components/FirstRunGuide';
import { Dashboard } from './pages/Dashboard';
import type { DisasterTab } from './pages/DisasterOpsStudio';
import type { MedTab } from './pages/MedicalVaultSystem';
import type { MapPinFocus } from './pages/MapPortal';
import type { LanAuthInfo, PageId, SystemSnapshot } from './types';

const SetupWizard = lazy(() => import('./pages/SetupWizard').then((m) => ({ default: m.SetupWizard })));
const DisasterOpsStudio = lazy(() => import('./pages/DisasterOpsStudio').then((m) => ({ default: m.DisasterOpsStudio })));
const UniversalSearchKiwix = lazy(() => import('./pages/UniversalSearchKiwix').then((m) => ({ default: m.UniversalSearchKiwix })));
const MapPortal = lazy(() => import('./pages/MapPortal').then((m) => ({ default: m.MapPortal })));
const AiRagWorkspace = lazy(() => import('./pages/AiRagWorkspace').then((m) => ({ default: m.AiRagWorkspace })));
const PdfReaderPage = lazy(() => import('./pages/PdfReaderPage').then((m) => ({ default: m.PdfReaderPage })));
const TranslationStudio = lazy(() => import('./pages/TranslationStudio').then((m) => ({ default: m.TranslationStudio })));
const MedicalVaultSystem = lazy(() => import('./pages/MedicalVaultSystem').then((m) => ({ default: m.MedicalVaultSystem })));
const DiskMediaExplorer = lazy(() => import('./pages/DiskMediaExplorer').then((m) => ({ default: m.DiskMediaExplorer })));
const OpsJournalPage = lazy(() => import('./pages/OpsJournalPage').then((m) => ({ default: m.OpsJournalPage })));
const LanMeshChat = lazy(() => import('./pages/LanMeshChat').then((m) => ({ default: m.LanMeshChat })));
const ItToolsPage = lazy(() => import('./pages/ItToolsPage').then((m) => ({ default: m.ItToolsPage })));
const AndroidSettingsPage = lazy(() => import('./pages/AndroidSettingsPage').then((m) => ({ default: m.AndroidSettingsPage })));
const CreditsPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.CreditsPage })));
const KioskA11yPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.KioskA11yPage })));
const CommunityBoardPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.CommunityBoardPage })));
const DiskClonePage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.DiskClonePage })));
const DiagReportPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.DiagReportPage })));
const MapJournalPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.MapJournalPage })));
const DocStudioPage = lazy(() => import('./pages/UtilityPages').then((m) => ({ default: m.DocStudioPage })));

export default function App() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [lanInfo, setLanInfo] = useState<LanAuthInfo | null>(null);
  const [pinModalOpen, setPinModalOpen] = useState(false);
  const [pinInput, setPinInput] = useState('');
  const [pinErr, setPinErr] = useState('');
  const [lang, setLangState] = useState<Lang>(() => {
    const saved = localStorage.getItem('siginak_lang');
    return saved === 'en' ? 'en' : 'tr';
  });
  const [theme, setThemeState] = useState<ThemeMode>(() => {
    const saved = localStorage.getItem('siginak_theme');
    return saved === 'light' ? 'light' : 'dark';
  });
  const [fontScale, setFontScaleState] = useState<FontScaleMode>(() => {
    const saved = localStorage.getItem('siginak_a11y_scale');
    return saved === 'large' || saved === 'xlarge' ? saved : 'normal';
  });
  const [highContrast, setHighContrastState] = useState<boolean>(() => localStorage.getItem('siginak_a11y_contrast') === '1');
  const [ttsAssist, setTtsAssistState] = useState<boolean>(() => localStorage.getItem('siginak_a11y_tts') === '1');
  const [liveAnnouncement, setLiveAnnouncement] = useState('');
  const [kioskModalOpen, setKioskModalOpen] = useState(false);
  const [kioskPinInput, setKioskPinInput] = useState('');
  const [kioskErr, setKioskErr] = useState('');
  const [splashOpen, setSplashOpen] = useState<boolean>(() => {
    const p = new URLSearchParams(window.location.search);
    if (p.get('web') === '1') return false;
    return localStorage.getItem('siginak_hide_splash') !== '1';
  });
  const VALID_PAGES: ReadonlySet<string> = new Set([
    'dashboard', 'disaster_ops', 'setup', 'search_kiwix', 'map', 'ai_rag', 'pdf',
    'translate', 'medical_vault', 'vault_explorer', 'ops_journal', 'it_tools', 'lan_mesh',
    'android_settings', 'credits', 'kiosk_a11y', 'community_board', 'disk_clone',
    'diag_report', 'smart_plan', 'map_journal', 'doc_studio', 'handsfree', 'family_card',
    'pills_barcode', 'flora_fungi', 'morse_sos', 'sdr_aprs', 'rf_lab',
  ]);
  const [page, setPage] = useState<PageId>(() => {
    const params = new URLSearchParams(window.location.search);
    const qPage = params.get('page');
    if (qPage && VALID_PAGES.has(qPage)) return qPage as PageId;
    const hMatch = window.location.hash.match(/page=([a-z0-9_]+)/i);
    if (hMatch && VALID_PAGES.has(hMatch[1])) return hMatch[1] as PageId;
    return 'dashboard';
  });
  const [visitedPages, setVisitedPages] = useState<Set<PageId>>(() => new Set([page]));
  const [searchTerm, setSearchTerm] = useState('');
  const [aiPrompt, setAiPrompt] = useState('');
  const [pdfTarget, setPdfTarget] = useState<{ file: string; page: number; nonce?: number } | null>(null);
  const [focusPin, setFocusPin] = useState<MapPinFocus | null>(null);
  const [disasterTab, setDisasterTab] = useState<{ tab: DisasterTab; nonce: number } | null>(null);
  const [medTab, setMedTab] = useState<{ tab: MedTab; nonce: number } | null>(null);
  const [navShortcutKey, setNavShortcutKey] = useState<string | null>(null);
  const [aiSubTab, setAiSubTab] = useState<{ tab: 'chat' | 'handsfree' | 'hardware'; nonce: number } | null>(null);
  const [opsTab, setOpsTab] = useState<{ tab: 'tasks' | 'diary' | 'notes' | 'field_forms' | 'map_journal' | 'doc_studio'; nonce: number } | null>(null);
  const [setupLaunch, setSetupLaunch] = useState<{ tab?: 'detect' | 'catalog' | 'profiles' | 'remote' | 'recovery' | 'clone_diag'; catFilter?: string; diagSub?: 'diag' | 'clone' | 'bundle'; focusPlanner?: boolean; nonce: number } | null>(null);
  const [lanFocus, setLanFocus] = useState<{ section: string; nonce: number } | null>(null);
  const [firstRunDismissedRoots, setFirstRunDismissedRoots] = useState<Record<string, boolean>>(() => {
    try {
      const out: Record<string, boolean> = {};
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k?.startsWith('siginak_first_run_done::') && localStorage.getItem(k) === '1') {
          out[k.slice('siginak_first_run_done::'.length)] = true;
        }
      }
      return out;
    } catch {
      return {};
    }
  });
  const [firstRunManualOpen, setFirstRunManualOpen] = useState(false);
  const [ejectNotice, setEjectNotice] = useState('');
  const [bootSecs, setBootSecs] = useState(0);
  const [bootError, setBootError] = useState('');
  const statusInFlightRef = useRef(false);

  const handleNavigate = (p: PageId) => {
    if (snap?.kiosk_enabled && !(['search_kiwix', 'pdf', 'translate'] as PageId[]).includes(p)) {
      setPage('search_kiwix');
      return;
    }
    if (p === 'disaster_ops' && (navShortcutKey || page === 'disaster_ops')) {
      setDisasterTab({ tab: 'quake', nonce: Date.now() });
    }
    if (p === 'medical_vault' && (navShortcutKey || page === 'medical_vault')) {
      setMedTab({ tab: 'triage', nonce: Date.now() });
    }
    if (p === 'ai_rag' && navShortcutKey === 'sc_handsfree') {
      setAiSubTab({ tab: 'chat', nonce: Date.now() });
    }
    if (p === 'ops_journal' && (navShortcutKey === 'sc_map_journal' || navShortcutKey === 'sc_doc_studio')) {
      setOpsTab({ tab: 'tasks', nonce: Date.now() });
    }
    setNavShortcutKey(null);
    setPage(p);
    announce(DICT[lang].nav[p] || p, true);
  };

  const handleSelectShortcut = (key: string, p: PageId, subTab?: string) => {
    if (snap?.kiosk_enabled && !(['search_kiwix', 'pdf', 'translate'] as PageId[]).includes(p)) {
      setPage('search_kiwix');
      return;
    }
    setNavShortcutKey(key);
    const n = Date.now();
    if (p === 'disaster_ops' && subTab) {
      setDisasterTab({ tab: subTab as DisasterTab, nonce: n });
    } else if (p === 'medical_vault' && subTab) {
      setMedTab({ tab: subTab as MedTab, nonce: n });
    } else if (p === 'ai_rag' && subTab) {
      setAiSubTab({ tab: subTab as 'chat' | 'handsfree' | 'hardware', nonce: n });
    } else if (p === 'ops_journal' && subTab) {
      setOpsTab({ tab: subTab as 'tasks' | 'diary' | 'notes' | 'field_forms' | 'map_journal' | 'doc_studio', nonce: n });
    } else if (p === 'lan_mesh' && subTab) {
      setLanFocus({ section: subTab, nonce: n });
    } else if (p === 'setup' && subTab) {
      if (subTab === 'smart_plan') {
        setSetupLaunch({ tab: 'catalog', focusPlanner: true, nonce: n });
      } else if (subTab === 'clone' || subTab === 'diag' || subTab === 'bundle') {
        setSetupLaunch({ tab: 'clone_diag', diagSub: subTab, nonce: n });
      }
    }
    setPage(p);
    announce(subTab || p, true);
  };

  const openDisasterTab = (tab: DisasterTab) => {
    setNavShortcutKey(tab === 'sdr' ? 'sc_sdr' : tab === 'rf_lab' ? 'sc_rf_lab' : null);
    setDisasterTab({ tab, nonce: Date.now() });
    setPage('disaster_ops');
  };

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    localStorage.setItem('siginak_theme', theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.setAttribute('data-a11y-scale', fontScale);
    localStorage.setItem('siginak_a11y_scale', fontScale);
  }, [fontScale]);

  useEffect(() => {
    if (highContrast) document.documentElement.setAttribute('data-a11y-contrast', 'high');
    else document.documentElement.removeAttribute('data-a11y-contrast');
    localStorage.setItem('siginak_a11y_contrast', highContrast ? '1' : '0');
  }, [highContrast]);

  useEffect(() => {
    localStorage.setItem('siginak_a11y_tts', ttsAssist ? '1' : '0');
  }, [ttsAssist]);

  useEffect(() => {
    if (snap?.kiosk_enabled && !(['search_kiwix', 'pdf', 'translate'] as PageId[]).includes(page)) {
      setPage('search_kiwix');
      setVisitedPages((vp) => new Set([...vp, 'search_kiwix']));
    }
  }, [snap?.kiosk_enabled, page]);

  const setFontScale = (next: FontScaleMode) => {
    setFontScaleState(next);
    fetch('/api/settings', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ a11y_font_scale: next }) }).catch(() => {});
  };
  const setHighContrast = (next: boolean) => {
    setHighContrastState(next);
    fetch('/api/settings', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ a11y_high_contrast: next }) }).catch(() => {});
  };
  const setTtsAssist = (next: boolean) => {
    setTtsAssistState(next);
    fetch('/api/settings', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ a11y_tts_assist: next }) }).catch(() => {});
  };
  const announce = (msg: string, speakIfEnabled = true) => {
    setLiveAnnouncement(msg);
    if (speakIfEnabled && ttsAssist && msg.trim()) {
      void speakOfflineTts(msg, lang);
    }
  };

  const unlockKioskMode = async () => {
    setKioskErr('');
    const r = await fetch('/api/kiosk/unlock', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ pin: kioskPinInput.trim() }),
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j?.ok) {
      setKioskModalOpen(false);
      setKioskPinInput('');
      await fetchStatus(true);
    } else {
      setKioskErr(j?.error || (lang === 'en' ? 'Incorrect Kiosk PIN.' : 'Kiosk PIN kodu hatalı.'));
    }
  };

  const setTheme = (next: ThemeMode) => setThemeState(next);
  const toggleTheme = () => setThemeState((t) => (t === 'dark' ? 'light' : 'dark'));

  useEffect(() => {
    setVisitedPages((prev) => {
      if (prev.has(page)) return prev;
      const next = new Set(prev);
      next.add(page);
      return next;
    });
    try {
      const targetHash = `#page=${page}`;
      if (window.location.hash !== targetHash) {
        window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}${targetHash}`);
      }
    } catch { }
  }, [page]);

  useEffect(() => {
    const onHash = () => {
      const m = window.location.hash.match(/page=([a-z0-9_]+)/i);
      if (m && VALID_PAGES.has(m[1])) {
        const target = m[1] as PageId;
        if (!snap?.kiosk_enabled || (['search_kiwix', 'pdf', 'translate'] as PageId[]).includes(target)) {
          setPage(target);
        }
      }
    };
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, [snap?.kiosk_enabled]);

  const fetchLanInfo = async () => {
    try {
      const r = await fetch('/api/lan/info');
      if (r.ok) setLanInfo(await r.json());
    } catch { }
  };

  // Detect 401 LAN_PIN_REQUIRED on any /api/* request and prompt operator for Pairing PIN
  useEffect(() => {
    const origFetch = window.fetch.bind(window);
    window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
      const res = await origFetch(input, init);
      try {
        const u = typeof input === 'string' ? input : input instanceof Request ? input.url : String(input);
        if (res.status === 401 && u.includes('/api/') && !u.includes('/api/lan/')) {
          setPinModalOpen(true);
          fetchLanInfo();
        }
      } catch { }
      return res;
    };
    return () => {
      window.fetch = origFetch;
    };
  }, []);

  const fetchStatus = async (force = false) => {
    if (!force && statusInFlightRef.current) return;
    statusInFlightRef.current = true;
    const ctrl = new AbortController();
    const tid = setTimeout(() => ctrl.abort(), 7000);
    try {
      const r = await fetch('/api/status', { signal: ctrl.signal, cache: 'no-store' });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const j: SystemSnapshot = await r.json();
      setBootError('');
      if (!snap) {
        if (j.lang === 'en' || j.lang === 'tr') {
          setLangState(j.lang);
          localStorage.setItem('siginak_lang', j.lang);
        }
        if (!j.usb_found) {
          setPage('setup');
          setVisitedPages((vp) => new Set([...vp, 'setup']));
        }
      }
      setSnap(j);
    } catch (e) {
      const errName = e instanceof Error ? e.name : '';
      const msg =
        errName === 'AbortError'
          ? (lang === 'en' ? 'Status request timed out (7s), retrying...' : 'Durum yanıtı zaman aşımına uğradı (7 sn), yeniden deneniyor...')
          : (e instanceof Error ? e.message : String(e));
      setBootError(msg);
    } finally {
      clearTimeout(tid);
      statusInFlightRef.current = false;
    }
  };

  const setLang = async (next: Lang) => {
    setLangState(next);
    localStorage.setItem('siginak_lang', next);
    try {
      await fetch('/api/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ lang: next }),
      });
      fetchStatus();
    } catch { }
  };

  useEffect(() => {
    const openIncomingPdf = (url: unknown) => {
      if (typeof url === 'string' && url.trim()) {
        setPdfTarget({ file: url.trim(), page: 1, nonce: Date.now() });
        setPage('pdf');
      }
    };
    const onMsg = (ev: MessageEvent) => {
      if (ev.data?.type === 'siginak_open_pdf' && ev.data?.url) {
        openIncomingPdf(ev.data.url);
      } else if (ev.data?.type === 'siginak_nav' && ev.data?.q) {
        if (ev.data.tab === 'search_kiwix') {
          setSearchTerm(String(ev.data.q));
          setPage('search_kiwix');
        } else if (ev.data.tab === 'ai_rag') {
          setAiPrompt(
            lang === 'en'
              ? `Provide emergency, field response, and first-aid guidance for "${String(ev.data.q)}".`
              : `"${String(ev.data.q)}" hakkında acil durum, saha ve ilk yardım bilgisi ver.`
          );
          setPage('ai_rag');
        }
      }
    };
    window.addEventListener('message', onMsg);
    let bc: BroadcastChannel | null = null;
    try {
      if (typeof BroadcastChannel !== 'undefined') {
        bc = new BroadcastChannel('siginak_pdf_open');
        bc.onmessage = (ev) => {
          if (ev.data?.type === 'siginak_open_pdf' && ev.data?.url) {
            openIncomingPdf(ev.data.url);
          }
        };
      }
    } catch { }
    return () => {
      window.removeEventListener('message', onMsg);
      try { bc?.close(); } catch { }
    };
  }, [lang]);

  useEffect(() => {
    if (snap) return;
    const t = setInterval(() => setBootSecs((s) => s + 1), 1000);
    return () => clearInterval(t);
  }, [Boolean(snap)]);

  useEffect(() => {
    const params = new URLSearchParams(location.search);
    const t = params.get('tab');
    const q = params.get('q');
    const fileParam = params.get('file');
    if (t === 'rag') setPage('ai_rag');
    if (t === 'pdf' && fileParam) {
      setPdfTarget({ file: fileParam, page: Number(params.get('page') || '1') || 1, nonce: Date.now() });
      setPage('pdf');
    }
    if (q) setAiPrompt(q);
    fetchStatus();
    fetchLanInfo();
    const ms = !snap || (snap.services.ai && !snap.services.ai_ready) ? 1000 : 4000;
    const id = setInterval(() => {
      fetchStatus();
    }, ms);
    return () => clearInterval(id);
  }, [Boolean(snap), snap?.services.ai, snap?.services.ai_ready]);

  const handleQuickAi = async (model: string) => {
    if (!snap) return;
    const is4b = model.includes('4B');
    const is14b = model.includes('14B');
    const hw = snap.hardware;
    const mode = hw?.recommended_mode || 'vulkan';
    const layers = mode === 'cpu' ? 0 : (is4b ? Math.min(28, hw?.recommended_layers ?? 28) : is14b ? Math.min(12, hw?.recommended_layers ?? 12) : Math.min(20, hw?.recommended_layers ?? 20));
    await fetch('/api/ai/switch', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        model,
        gpu_layers: layers,
        context_size: 4096,
        threads: Math.min(8, snap.cpu_threads),
        mode,
        use_bge_m3: false,
      }),
    });
    fetchStatus();
  };

  const handleToggleLan = async (enable: boolean) => {
    await fetch('/api/lan/toggle', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enable }),
    });
    await fetchStatus();
    await fetchLanInfo();
  };

  const handleRotatePin = async () => {
    try {
      const r = await fetch('/api/lan/pin', { method: 'POST' });
      if (r.ok) {
        const j = await r.json();
        setLanInfo((prev) => (prev ? { ...prev, pin: j.pin } : prev));
      }
    } catch { }
  };

  const submitLanPin = async () => {
    setPinErr('');
    try {
      const r = await fetch('/api/lan/pair', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ pin: pinInput.trim() }),
      });
      if (r.ok) {
        setPinModalOpen(false);
        setPinInput('');
        await fetchLanInfo();
        await fetchStatus();
      } else {
        setPinErr(lang === 'en' ? 'Invalid 6-digit PIN.' : 'Geçersiz 6 haneli PIN.');
      }
    } catch {
      setPinErr(lang === 'en' ? 'Connection failed.' : 'Bağlantı hatası.');
    }
  };

  const handleSafeEject = async () => {
    const r = await fetch('/api/services/stop-all', { method: 'POST' });
    const j = await r.json();
    setEjectNotice(j.message || (lang === 'en' ? 'All child processes stopped.' : 'Tüm alt süreçler durduruldu.'));
    fetchStatus();
  };

  const handleGlobalRefresh = async (nextSnap?: SystemSnapshot) => {
    if (nextSnap && nextSnap.usb_root) {
      setSnap(nextSnap);
      window.dispatchEvent(new CustomEvent('siginak-refresh'));
      return;
    }
    try {
      const r = await fetch('/api/usb/refresh', { method: 'POST' });
      const j = await r.json();
      if (j?.snapshot) {
        setSnap(j.snapshot);
      } else {
        await fetchStatus();
      }
    } catch {
      await fetchStatus();
    }
    fetchLanInfo();
    window.dispatchEvent(new CustomEvent('siginak-refresh'));
  };

  useEffect(() => {
    if (snap?.usb_root) {
      window.dispatchEvent(new CustomEvent('siginak-refresh'));
    }
  }, [snap?.usb_root]);

  if (!snap) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-3 bg-[#080e1d] px-4 text-center font-mono text-sm text-[#7bd0ff]">
        <div>{lang === 'en' ? 'Starting SHELTER PORTAL...' : 'SIĞINAK PORTAL başlatılıyor...'}</div>
        {(bootSecs >= 3 || bootError) && (
          <div className="flex max-w-md flex-col items-center gap-2 rounded-lg border border-[#1e293b] bg-[#0f172a] p-3 text-xs text-slate-300">
            <div>
              {lang === 'en'
                ? `Scanning attached storage & initializing services (${bootSecs}s)...`
                : `Takılı disk ve yerel servisler hazırlanıyor (${bootSecs} sn)...`}
            </div>
            {bootError && <div className="text-[11px] text-amber-300">{bootError}</div>}
            <button
              type="button"
              onClick={() => fetchStatus(true)}
              className="rounded border border-sky-500/40 bg-sky-500/15 px-3 py-1 text-xs text-sky-300 hover:bg-sky-500/25"
            >
              {lang === 'en' ? 'Retry' : 'Yeniden Dene'}
            </button>
          </div>
        )}
      </div>
    );
  }

  const pageFallback = (
    <div className="flex min-h-[220px] items-center justify-center rounded-lg border border-[#1e293b] bg-[#0b1120] font-mono text-xs text-[#7bd0ff]">
      {lang === 'en' ? 'Loading module...' : 'Modül yükleniyor...'}
    </div>
  );

  const currentRootForShell = snap.usb_root || 'default';
  const isFreshDiskForShell = Boolean(
    !snap.marker_present &&
    !snap.runtime?.kit_tier &&
    snap.zim_count === 0 &&
    snap.pdf_count === 0 &&
    snap.models.length === 0 &&
    snap.apks.length === 0
  );
  const firstRunOpenForShell = firstRunManualOpen || Boolean(isFreshDiskForShell && !firstRunDismissedRoots[currentRootForShell]);

  return (
    <A11yContext.Provider value={{ fontScale, highContrast, ttsAssist, liveAnnouncement, setFontScale, setHighContrast, setTtsAssist, announce }}>
    <ThemeContext.Provider value={{ theme, setTheme, toggleTheme }}>
    <LangContext.Provider value={{ lang, setLang, t: DICT[lang] }}>
      <div aria-live="polite" className="sr-only">{liveAnnouncement}</div>
      <Shell
        snap={snap}
        active={page}
        activeShortcutKey={navShortcutKey}
        lanInfo={lanInfo}
        onOpenPinModal={() => setPinModalOpen(true)}
        onOpenKioskUnlock={() => { setKioskModalOpen(true); setKioskErr(''); }}
        onRotatePin={handleRotatePin}
        onNavigate={handleNavigate}
        onSelectShortcut={handleSelectShortcut}
        onOpenSplash={() => setSplashOpen(true)}
        onOpenFirstRun={() => setFirstRunManualOpen(true)}
        suppressAutoRepair={firstRunOpenForShell}
        onUniversalSearch={(q) => { setSearchTerm(q); handleNavigate('search_kiwix'); }}
        onSafeEject={handleSafeEject}
        onRefresh={handleGlobalRefresh}
      >
        {ejectNotice && (
          <div className="mb-3 flex items-center justify-between rounded border border-[#10b981] bg-[#10b981]/15 px-4 py-2 text-xs text-[#56e5a9]">
            <span>{ejectNotice}</span>
            <button onClick={() => setEjectNotice('')} className="font-bold">OK</button>
          </div>
        )}

        <Suspense fallback={pageFallback}>
          {/* Mount heavy workspaces on first visit and keep mounted so AI streams, Kiwix, Map & PDF state are preserved */}
          <div className={page === 'dashboard' ? 'block' : 'hidden'}>
            <Dashboard
              snap={snap}
              onNavigate={handleNavigate}
              onSelectShortcut={handleSelectShortcut}
              onOpenDisasterTab={openDisasterTab}
              onQuickAi={handleQuickAi}
              onToggleLan={() => handleToggleLan(!snap.lan_enabled)}
              onRefresh={fetchStatus}
            />
          </div>
          {visitedPages.has('disaster_ops') && (
            <div className={page === 'disaster_ops' ? 'block' : 'hidden'}>
              <DisasterOpsStudio
                initialTab={disasterTab}
                onTabChange={(t) => setNavShortcutKey(t === 'sdr' ? 'sc_sdr' : t === 'rf_lab' ? 'sc_rf_lab' : null)}
                onNavigate={handleNavigate}
                onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
              />
            </div>
          )}
          {visitedPages.has('setup') && (
            <div className={page === 'setup' ? 'block' : 'hidden'}>
              <SetupWizard snap={snap} visible={page === 'setup'} initialLaunch={setupLaunch} onNavigate={handleNavigate} onRefresh={handleGlobalRefresh} />
            </div>
          )}
          {visitedPages.has('search_kiwix') && (
            <div className={page === 'search_kiwix' ? 'block' : 'hidden'}>
              <UniversalSearchKiwix
                initialQuery={searchTerm}
                usbRoot={snap.usb_root}
                zimCount={snap.zim_count}
                visible={page === 'search_kiwix'}
                onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
                onOpenPdf={(file, pg) => { setPdfTarget({ file, page: pg }); handleNavigate('pdf'); }}
                onOpenMapPin={(lat, lon, note) => { setFocusPin({ lat, lon, note, nonce: Date.now() }); handleNavigate('map'); }}
                onNavigate={handleNavigate}
              />
            </div>
          )}
          {visitedPages.has('map') && (
            <div className={page === 'map' ? 'block' : 'hidden'}>
              <MapPortal
                visible={page === 'map'}
                usbRoot={snap.usb_root}
                hasWhisper={Boolean(snap.services.has_whisper)}
                focusPin={focusPin}
                onOpenWorldCatalog={() => {
                  setSetupLaunch({ tab: 'catalog', catFilter: 'map', nonce: Date.now() });
                  handleNavigate('setup');
                }}
              />
            </div>
          )}
          {visitedPages.has('ai_rag') && (
            <div className={page === 'ai_rag' ? 'block' : 'hidden'}>
              <AiRagWorkspace
                snap={snap}
                initialSub={aiSubTab}
                onSubChange={(s) => setNavShortcutKey(s === 'handsfree' ? 'sc_handsfree' : null)}
                pendingPrompt={aiPrompt}
                onClearPending={() => setAiPrompt('')}
                onOpenPdf={(file, pg) => { setPdfTarget({ file, page: pg }); handleNavigate('pdf'); }}
                onRefresh={fetchStatus}
              />
            </div>
          )}
          {visitedPages.has('pdf') && (
            <div className={page === 'pdf' ? 'block' : 'hidden'}>
              <PdfReaderPage
                initialTarget={pdfTarget}
                usbRoot={snap.usb_root}
                pdfCount={snap.pdf_count}
                visible={page === 'pdf'}
                onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
              />
            </div>
          )}
          {visitedPages.has('translate') && (
            <div className={page === 'translate' ? 'block' : 'hidden'}>
              <TranslationStudio usbRoot={snap.usb_root} snap={snap} />
            </div>
          )}
          {visitedPages.has('medical_vault') && (
            <div className={page === 'medical_vault' ? 'block' : 'hidden'}>
              <MedicalVaultSystem
                snap={snap}
                initialTab={medTab}
                onTabChange={(t) =>
                  setNavShortcutKey(
                    t === 'pills_barcode' ? 'sc_pills'
                      : t === 'flora_fungi' ? 'sc_flora'
                        : t === 'vault_sos' ? 'sc_morse'
                          : t === 'family_vault' ? 'sc_family_card'
                            : null
                  )
                }
              />
            </div>
          )}
          {visitedPages.has('ops_journal') && (
            <div className={page === 'ops_journal' ? 'block' : 'hidden'}>
              <OpsJournalPage
                snap={snap}
                visible={page === 'ops_journal'}
                initialTab={opsTab}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
              />
            </div>
          )}
          {visitedPages.has('vault_explorer') && (
            <div className={page === 'vault_explorer' ? 'block' : 'hidden'}>
              <DiskMediaExplorer
                snap={snap}
                visible={page === 'vault_explorer'}
                onOpenPdf={(file, pg) => { setPdfTarget({ file, page: pg }); handleNavigate('pdf'); }}
                onNavigate={handleNavigate}
              />
            </div>
          )}
          {visitedPages.has('it_tools') && (
            <div className={page === 'it_tools' ? 'block' : 'hidden'}>
              <ItToolsPage />
            </div>
          )}
          {visitedPages.has('lan_mesh') && (
            <div className={page === 'lan_mesh' ? 'block' : 'hidden'}>
              <LanMeshChat
                snap={snap}
                focusSection={lanFocus}
                onToggleLan={handleToggleLan}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
                onOpenFieldForms={() => {
                  setOpsTab({ tab: 'field_forms', nonce: Date.now() });
                  handleNavigate('ops_journal');
                }}
              />
            </div>
          )}
          {visitedPages.has('android_settings') && (
            <div className={page === 'android_settings' ? 'block' : 'hidden'}>
              <AndroidSettingsPage snap={snap} onNavigate={handleNavigate} onSafeEject={handleSafeEject} onRefresh={fetchStatus} />
            </div>
          )}
          {visitedPages.has('credits') && (
            <div className={page === 'credits' ? 'block' : 'hidden'}>
              <CreditsPage />
            </div>
          )}
          {visitedPages.has('kiosk_a11y') && (
            <div className={page === 'kiosk_a11y' ? 'block' : 'hidden'}>
              <KioskA11yPage snap={snap} onRefresh={fetchStatus} />
            </div>
          )}
          {visitedPages.has('community_board') && (
            <div className={page === 'community_board' ? 'block' : 'hidden'}>
              <CommunityBoardPage
                snap={snap}
                onToggleLan={handleToggleLan}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
                onOpenFieldForms={() => {
                  setOpsTab({ tab: 'field_forms', nonce: Date.now() });
                  handleNavigate('ops_journal');
                }}
              />
            </div>
          )}
          {visitedPages.has('disk_clone') && (
            <div className={page === 'disk_clone' ? 'block' : 'hidden'}>
              <DiskClonePage snap={snap} onRefresh={fetchStatus} onNavigate={handleNavigate} />
            </div>
          )}
          {visitedPages.has('diag_report') && (
            <div className={page === 'diag_report' ? 'block' : 'hidden'}>
              <DiagReportPage snap={snap} onRefresh={fetchStatus} onNavigate={handleNavigate} />
            </div>
          )}
          {visitedPages.has('smart_plan') && (
            <div className={page === 'smart_plan' ? 'block' : 'hidden'}>
              <SetupWizard snap={snap} visible={page === 'smart_plan'} standalonePlanner onNavigate={handleNavigate} onRefresh={handleGlobalRefresh} />
            </div>
          )}
          {visitedPages.has('map_journal') && (
            <div className={page === 'map_journal' ? 'block' : 'hidden'}>
              <MapJournalPage
                snap={snap}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
              />
            </div>
          )}
          {visitedPages.has('doc_studio') && (
            <div className={page === 'doc_studio' ? 'block' : 'hidden'}>
              <DocStudioPage />
            </div>
          )}
          {visitedPages.has('handsfree') && (
            <div className={page === 'handsfree' ? 'block' : 'hidden'}>
              <AiRagWorkspace
                snap={snap}
                standaloneSub="handsfree"
                pendingPrompt={aiPrompt}
                onClearPending={() => setAiPrompt('')}
                onOpenPdf={(file, pg) => { setPdfTarget({ file, page: pg }); handleNavigate('pdf'); }}
                onRefresh={fetchStatus}
              />
            </div>
          )}
          {visitedPages.has('family_card') && (
            <div className={page === 'family_card' ? 'block' : 'hidden'}>
              <MedicalVaultSystem snap={snap} standaloneTab="family_vault" />
            </div>
          )}
          {visitedPages.has('pills_barcode') && (
            <div className={page === 'pills_barcode' ? 'block' : 'hidden'}>
              <MedicalVaultSystem snap={snap} standaloneTab="pills_barcode" />
            </div>
          )}
          {visitedPages.has('flora_fungi') && (
            <div className={page === 'flora_fungi' ? 'block' : 'hidden'}>
              <MedicalVaultSystem snap={snap} standaloneTab="flora_fungi" />
            </div>
          )}
          {visitedPages.has('morse_sos') && (
            <div className={page === 'morse_sos' ? 'block' : 'hidden'}>
              <MedicalVaultSystem snap={snap} standaloneTab="vault_sos" />
            </div>
          )}
          {visitedPages.has('sdr_aprs') && (
            <div className={page === 'sdr_aprs' ? 'block' : 'hidden'}>
              <DisasterOpsStudio
                standaloneTab="sdr"
                onNavigate={handleNavigate}
                onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
              />
            </div>
          )}
          {visitedPages.has('rf_lab') && (
            <div className={page === 'rf_lab' ? 'block' : 'hidden'}>
              <DisasterOpsStudio
                standaloneTab="rf_lab"
                onNavigate={handleNavigate}
                onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
                onOpenMapPin={(lat, lon, note) => {
                  setFocusPin({ lat, lon, note, nonce: Date.now() });
                  handleNavigate('map');
                }}
              />
            </div>
          )}
        </Suspense>
      </Shell>

      <SelectionTranslator
        onAskAi={(txt) => { setAiPrompt(txt); handleNavigate('ai_rag'); }}
        onOpenNotes={() => {
          handleNavigate('ops_journal');
          setTimeout(() => window.dispatchEvent(new CustomEvent('siginak-open-notes')), 50);
        }}
      />

      {(() => {
        const currentRoot = snap.usb_root || 'default';
        const isFreshEmptyDisk = Boolean(
          !snap.marker_present &&
          !snap.runtime?.kit_tier &&
          snap.zim_count === 0 &&
          snap.pdf_count === 0 &&
          snap.models.length === 0 &&
          snap.apks.length === 0
        );
        const firstRunAutoOpen = Boolean(isFreshEmptyDisk && !firstRunDismissedRoots[currentRoot]);
        const firstRunOpen = firstRunManualOpen || firstRunAutoOpen;
        return (
          <>
            {splashOpen && !firstRunOpen && (
              <WelcomeSplash
                snap={snap}
                onClose={() => setSplashOpen(false)}
                onOpenFirstRun={() => setFirstRunManualOpen(true)}
                onOpenCredits={() => {
                  setSplashOpen(false);
                  handleNavigate('credits');
                }}
                onEnter={(targetPage, opts) => {
                  if (opts?.setupCatalogMap) {
                    setSetupLaunch({ tab: 'catalog', catFilter: 'map', nonce: Date.now() });
                  }
                  if (targetPage) handleNavigate(targetPage);
                  setSplashOpen(false);
                }}
              />
            )}

            {firstRunOpen && (
              <FirstRunGuide
                snap={snap}
                onRefresh={handleGlobalRefresh}
                onClose={(usbRoot) => {
                  const keyRoot = usbRoot || currentRoot;
                  try { localStorage.setItem(firstRunDoneKey(keyRoot), '1'); } catch { /* ignore */ }
                  setFirstRunDismissedRoots((prev) => ({ ...prev, [keyRoot]: true }));
                  setFirstRunManualOpen(false);
                }}
                onOpenSetup={() => {
                  setSplashOpen(false);
                  setSetupLaunch({ tab: 'catalog', nonce: Date.now() });
                  handleNavigate('setup');
                }}
              />
            )}
          </>
        );
      })()}

      {pinModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#0b1120]/85 p-4 backdrop-blur-xs">
          <div className="w-full max-w-sm rounded-xl border border-[#f59e0b]/60 bg-[#111827] p-5 shadow-2xl space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 text-sm font-bold text-[#ffc174]">
                <KeyRound className="h-4 w-4 text-[#f59e0b]" />
                <span>{lang === 'en' ? 'LAN Operator PIN Required' : 'LAN Operatör PIN Gerekli'}</span>
              </div>
              <button onClick={() => setPinModalOpen(false)} className="text-[#94a3b8] hover:text-white"><X className="h-4 w-4" /></button>
            </div>
            <p className="text-xs text-[#cbd5e1]">
              {lang === 'en'
                ? 'Reading, map, Kiwix, translation and AI chat stay open without a PIN. Enter the 6-digit PIN shown on the host PC top bar to unlock system & file write controls.'
                : 'Okuma, harita, Kiwix, çeviri ve yapay zeka sohbeti PIN olmadan çalışır. Sistem ve dosya değiştirme kontrollerini açmak için ana bilgisayardaki 6 haneli PIN kodunu girin.'}
            </p>
            <input
              autoFocus
              maxLength={6}
              inputMode="numeric"
              value={pinInput}
              onChange={(e) => setPinInput(e.target.value.replace(/\D/g, ''))}
              onKeyDown={(e) => e.key === 'Enter' && submitLanPin()}
              placeholder="000000"
              className="w-full rounded border border-[#38bdf8] bg-[#0b1120] px-3 py-2 text-center font-mono text-lg tracking-[0.35em] text-[#f8fafc]"
            />
            {pinErr && (
              <div className="flex items-center gap-1.5 text-xs text-[#fca5a5]">
                <ShieldAlert className="h-3.5 w-3.5" />{pinErr}
              </div>
            )}
            <button
              onClick={submitLanPin}
              className="w-full rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
            >
              {lang === 'en' ? 'Unlock Session' : 'Oturumu Aç'}
            </button>
          </div>
        </div>
      )}

      {kioskModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#0b1120]/85 p-4 backdrop-blur-xs">
          <div className="w-full max-w-sm rounded-xl border border-[#f59e0b]/60 bg-[#111827] p-5 shadow-2xl space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 text-sm font-bold text-[#ffc174]">
                <KeyRound className="h-4 w-4 text-[#f59e0b]" />
                <span>{lang === 'en' ? 'Supervisor / Teacher PIN Required' : 'Kiosk Modundan Çıkış (Sorumlu PIN)'}</span>
              </div>
              <button onClick={() => setKioskModalOpen(false)} className="text-[#94a3b8] hover:text-white"><X className="h-4 w-4" /></button>
            </div>
            <p className="text-xs text-[#cbd5e1]">
              {lang === 'en'
                ? 'Enter supervisor PIN to unlock full administration, settings, and download tools.'
                : 'Tam yönetim, ayarlar ve indirme araçlarını açmak için öğretmen / sığınak sorumlusu PIN kodunu girin.'}
            </p>
            <input
              autoFocus
              type="password"
              value={kioskPinInput}
              onChange={(e) => setKioskPinInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && unlockKioskMode()}
              placeholder="PIN"
              className="w-full rounded border border-[#38bdf8] bg-[#0b1120] px-3 py-2 text-center font-mono text-lg text-[#f8fafc]"
            />
            {kioskErr && <div className="text-xs text-[#fca5a5]">{kioskErr}</div>}
            <button onClick={unlockKioskMode} className="w-full rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120]">
              {lang === 'en' ? 'Unlock Kiosk' : 'Kiosk Kilidini Aç'}
            </button>
          </div>
        </div>
      )}
    </LangContext.Provider>
    </ThemeContext.Provider>
    </A11yContext.Provider>
  );
}
