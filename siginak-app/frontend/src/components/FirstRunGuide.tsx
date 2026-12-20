import { useEffect, useMemo, useState } from 'react';
import {
  ArrowLeft, ArrowRight, Bot, CheckCircle2, Cpu, Download, FolderOpen,
  GraduationCap, HardDrive, HeartPulse, Languages, Lock, Mic, Moon,
  RefreshCw, ShieldAlert, Sparkles, Sun, Wifi, X,
} from 'lucide-react';
import { useA11y, type FontScaleMode } from '../accessibility';
import { useLang } from '../i18n';
import { useTheme } from '../theme';
import type { CatalogItem, DriveInfo, SystemSnapshot } from '../types';

type Tier = '16g' | '32g' | '64g' | '128g' | '256g' | '512g' | '1024g' | 'max';
type Purpose = 'disaster' | 'medical' | 'education' | 'kiosk' | 'everything';
type DownloadMethod = 'direct' | 'torrent';

const ALL_TIERS: Tier[] = ['16g', '32g', '64g', '128g', '256g', '512g', '1024g', 'max'];

/** İşletim sisteminin gösterdiği GiB değerinden önerilen kit tier'ı (backend ile aynı eşikler). */
function tierFromGiB(gib: number): Tier {
  if (gib >= 1900) return 'max';
  if (gib >= 900) return '1024g';
  if (gib >= 400) return '512g';
  if (gib >= 200) return '256g';
  if (gib >= 100) return '128g';
  if (gib >= 50) return '64g';
  if (gib >= 25) return '32g';
  return '16g';
}

function tierLabel(t: Tier): string {
  if (t === '1024g') return '1 TB';
  if (t === 'max') return 'MAX';
  return t.replace('g', ' GB').toUpperCase();
}

/** 16G/32G... tiplerinin gerçek kullanılabilir GiB karşılığı: 128 GB etiket → ~115 GiB görünür. */
const TIER_GIB: Record<Tier, number> = {
  '16g': 14.4,
  '32g': 28.8,
  '64g': 57.5,
  '128g': 115.0,
  '256g': 230.0,
  '512g': 460.0,
  '1024g': 931.3,
  max: 0,
};

function fmtMb(mb: number) {
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GiB` : `${mb} MB`;
}

export function firstRunDoneKey(usbRoot: string) {
  return `siginak_first_run_done::${usbRoot || 'default'}`;
}

const STEP_COUNT = 4;

export function FirstRunGuide({
  snap,
  onClose,
  onOpenSetup,
  onRefresh,
}: {
  snap: SystemSnapshot;
  onClose: (usbRoot?: string) => void;
  onOpenSetup: () => void;
  onRefresh: (nextSnap?: SystemSnapshot) => void | Promise<void>;
}) {
  const { lang, setLang } = useLang();
  const { theme, toggleTheme } = useTheme();
  const a11y = useA11y();
  const isEn = lang === 'en';

  const [step, setStep] = useState(0);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [drivesBusy, setDrivesBusy] = useState(false);
  const [driveMsg, setDriveMsg] = useState('');
  const [browsing, setBrowsing] = useState(false);

  const [purpose, setPurpose] = useState<Purpose>('disaster');
  const [kitLang, setKitLang] = useState<'both' | 'tr' | 'en'>(() => (lang === 'en' ? 'en' : 'both'));
  const [tierOverride, setTierOverride] = useState<Tier | null>(null);
  const [wantAi, setWantAi] = useState(true);
  const [wantVoice, setWantVoice] = useState(true);
  const [dlMethod, setDlMethod] = useState<DownloadMethod>('direct');

  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [preset, setPreset] = useState<{ total_mb: number; missing_mb: number; missing_ids: string[] } | null>(null);

  const autoTier = useMemo<Tier>(() => tierFromGiB(snap.disk_total_gb || 0), [snap.disk_total_gb]);
  const effectiveTier: Tier = tierOverride ?? (purpose === 'everything' ? 'max' : autoTier);
  const recommendedGiB = TIER_GIB[autoTier];

  const loadDrives = async () => {
    setDrivesBusy(true);
    try {
      const r = await fetch('/api/usb/drives');
      const j = await r.json();
      setDrives(Array.isArray(j.drives) ? j.drives : []);
    } catch {
      setDrives([]);
    } finally {
      setDrivesBusy(false);
    }
  };

  useEffect(() => {
    loadDrives();
  }, [snap.usb_root]);

  const selectDrivePath = async (targetPath: string) => {
    setDriveMsg('');
    setErr('');
    try {
      const r = await fetch('/api/usb/root', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path: targetPath, create: true }),
      });
      const j = await r.json();
      if (j?.ok) {
        setTierOverride(null);
        setPreset(null);
        setDriveMsg(isEn ? `Selected drive: ${j.path || targetPath}` : `Seçilen disk: ${j.path || targetPath}`);
        await onRefresh(j.snapshot);
      } else {
        setDriveMsg(j?.error || (isEn ? 'Failed to switch drive' : 'Disk değiştirilemedi'));
      }
    } catch (e) {
      setDriveMsg(String(e));
    }
  };

  const handleBrowse = async () => {
    setBrowsing(true);
    setDriveMsg('');
    try {
      const r = await fetch('/api/usb/browse', { method: 'POST' });
      const j = await r.json();
      if (j?.ok && j.path) {
        await selectDrivePath(j.path);
      }
    } catch {}
    setBrowsing(false);
  };

  useEffect(() => {
    if (step !== STEP_COUNT - 1) return;
    let cancelled = false;
    (async () => {
      try {
        const r = await fetch(`/api/catalog/preset?tier=${effectiveTier}&lang=${kitLang}`);
        const j = await r.json();
        if (!cancelled) {
          setPreset({
            total_mb: j.total_mb || 0,
            missing_mb: j.missing_mb || 0,
            missing_ids: j.missing_ids || [],
          });
        }
      } catch {
        if (!cancelled) setPreset(null);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [step, effectiveTier, kitLang, snap.usb_root]);

  const finish = (opts?: { openSetup?: boolean }) => {
    const rootKey = snap.usb_root || 'default';
    try {
      localStorage.setItem(firstRunDoneKey(rootKey), '1');
      localStorage.setItem(`siginak_first_run_prefs::${rootKey}`, JSON.stringify({
        purpose, kitLang, wantAi, wantVoice, dlMethod, tier: effectiveTier, at: Date.now(),
      }));
    } catch { /* ignore */ }
    onClose(rootKey);
    if (opts?.openSetup) onOpenSetup();
  };

  const startInstall = async () => {
    setBusy(true);
    setErr('');
    try {
      const [presetRes, catalogRes] = await Promise.all([
        fetch(`/api/catalog/preset?tier=${effectiveTier}&lang=${kitLang}`),
        fetch('/api/catalog'),
      ]);
      const jp = await presetRes.json();
      const jc = await catalogRes.json();
      const items = (jc.items || []) as CatalogItem[];
      const available = new Map(items.map((it) => [it.id, it]));
      const isInstalledOnTarget = (it: CatalogItem) => Boolean(it.installed_on_target ?? it.installed);

      const isVoice = (id: string) => id.startsWith('ai_whisper') || id.startsWith('ai_piper');
      const isAi = (id: string) => id.startsWith('ai_');

      // 1) Eksik temel çalıştırma motorları (Kiwix, KoboldCpp, Whisper STT, Piper TTS, Python/OCR/Argos, Harita)
      if (wantVoice) {
        await fetch('/api/disk/repair-missing', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ include_kit: false, download_method: dlMethod }),
        });
      }

      // 2) Seçili hazır kit + isteğe bağlı AI/Ses + torrent/direct tercihi
      const wantSet = new Set<string>((jp.missing_ids || []) as string[]);
      if (!wantVoice) {
        for (const rtId of snap.runtime?.missing_runtime_ids || []) {
          if (!isVoice(rtId)) wantSet.add(rtId);
        }
      }

      const ids: string[] = Array.from(wantSet).filter((id) => {
        const it = available.get(id);
        if (!it || !it.downloadable || isInstalledOnTarget(it)) return false;
        if (isVoice(id)) return wantVoice;
        if (isAi(id)) return wantAi;
        return true;
      });

      if (ids.length > 0) {
        const r = await fetch('/api/downloads/start', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            ids,
            kit_tier: effectiveTier,
            kit_lang: kitLang,
            download_method: dlMethod,
          }),
        });
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
      } else {
        await fetch('/api/usb/mark', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ path: snap.usb_root }),
        }).catch(() => {});
      }

      await onRefresh();
      finish({ openSetup: true });
    } catch (e) {
      setErr(isEn ? `Could not start download: ${String(e)}` : `İndirme başlatılamadı: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const purposes: Array<{ id: Purpose; icon: any; title: string; desc: string }> = [
    {
      id: 'disaster',
      icon: ShieldAlert,
      title: isEn ? 'Disaster & Survival' : 'Afet & Hayatta Kalma',
      desc: isEn ? 'First aid, water, shelter, repair, offline maps & radio' : 'İlk yardım, su, barınma, tamir, çevrimdışı harita & telsiz',
    },
    {
      id: 'medical',
      icon: HeartPulse,
      title: isEn ? 'Family Health & Clinic' : 'Aile Sağlığı & Saha Kliniği',
      desc: isEn ? 'Drug database, WHO/TCCC medical manuals, triage, OCR' : 'İlaç/barkod veritabanı, tıbbi kılavuzlar, triyaj, OCR',
    },
    {
      id: 'education',
      icon: GraduationCap,
      title: isEn ? 'Education & Encyclopedia' : 'Eğitim & Ansiklopedi',
      desc: isEn ? 'Wikipedia, science, engineering, code tools, TED' : 'Vikipedi, bilim, mühendislik, kod araçları, TED',
    },
    {
      id: 'kiosk',
      icon: Lock,
      title: isEn ? 'Shelter / School Kiosk' : 'Sığınak / Okul Kütüphanesi',
      desc: isEn ? 'Shared public terminal focus (PIN-locked kiosk option in Settings)' : 'Ortak erişim kütüphanesi (Ayarlardan PIN ile Kiosk moduna geçilebilir)',
    },
    {
      id: 'everything',
      icon: Sparkles,
      title: isEn ? 'Complete Archive (MAX)' : 'Tüm Arşiv (MAX)',
      desc: isEn ? 'Install everything that fits safely with 10% headroom' : '%10 güvenli boşluk payı bırakarak sığan en kapsamlı arşiv',
    },
  ];

  const runtimeMissingIds = snap.runtime?.missing_runtime_ids || [];
  const runtimeChecks = [
    {
      label: isEn ? 'Kiwix ZIM Server' : 'Kiwix ZIM Sunucusu',
      ok: Boolean(snap.runtime?.has_kiwix_bin),
    },
    {
      label: isEn ? 'KoboldCpp AI Engine' : 'KoboldCpp AI Motoru',
      ok: Boolean(snap.runtime?.has_kobold_bin),
    },
    {
      label: isEn ? 'Whisper STT (Voice Input)' : 'Whisper Ses Algılama (STT)',
      ok: Boolean(snap.runtime?.has_whisper ?? snap.services?.has_whisper),
    },
    {
      label: isEn ? 'Piper TTS (Turkish & English Voice)' : 'Piper Doğal Ses (TR + EN)',
      ok: Boolean(snap.runtime?.has_piper_tts ?? snap.services?.has_tts),
    },
    {
      label: isEn ? 'Python + OCR + Argos Translate' : 'Python + OCR + Argos Çeviri',
      ok: Boolean(snap.runtime?.has_python_bin && snap.runtime?.has_argos_models && snap.runtime?.has_tessdata),
    },
    {
      label: isEn ? 'Turkey Atlas & POI' : 'Türkiye Harita & 207K POI',
      ok: Boolean(snap.runtime?.has_web_harita),
    },
  ];

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center overflow-y-auto bg-[#0b1120]/95 p-4 backdrop-blur-sm">
      <div className="w-full max-w-3xl rounded-2xl border border-[#334155] bg-[#111827] p-5 md:p-7 shadow-2xl space-y-5">
        {/* Header */}
        <div className="flex items-start justify-between gap-3 border-b border-[#1e293b] pb-3">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2 text-[10px] font-bold uppercase tracking-wider text-[#f59e0b]">
              <span>
                {isEn
                  ? `Interactive Disk Setup • Step ${step + 1}/${STEP_COUNT}`
                  : `İlk Kurulum & Disk Seçimi • Adım ${step + 1}/${STEP_COUNT}`}
              </span>
              <span className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2 py-0.5 font-mono text-[#56e5a9]">
                {snap.usb_found ? `${(snap.disk_free_gb || 0).toFixed(1)} GiB ${isEn ? 'free' : 'boş'}` : (isEn ? 'No active archive' : 'Yeni Disk')}
              </span>
            </div>
            <h2 className="mt-1 text-lg md:text-xl font-bold text-[#f8fafc]">
              {isEn ? 'Prepare Your Offline Survival Vault' : 'Çevrimdışı Sığınak Diskinizi Birlikte Kuralım'}
            </h2>
            <div className="mt-2.5 grid grid-cols-4 gap-1.5">
              {[0, 1, 2, 3].map((idx) => (
                <button
                  key={idx}
                  type="button"
                  onClick={() => !busy && setStep(idx)}
                  className={`h-1.5 rounded-full transition-all ${idx <= step ? 'bg-[#f59e0b]' : 'bg-[#1e293b]'}`}
                  title={`Step ${idx + 1}`}
                />
              ))}
            </div>
          </div>
          <button
            onClick={() => finish()}
            className="rounded-lg border border-[#334155] p-1.5 text-[#94a3b8] hover:text-[#f8fafc]"
            title={isEn ? 'Close' : 'Kapat'}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Step 0: Preferences (Lang / Theme / Font) + Drive Picker */}
        {step === 0 && (
          <div className="space-y-4">
            {/* Appearance & Accessibility quick strip */}
            <div className="rounded-xl border border-[#334155] bg-[#0b1120] p-3.5 space-y-2.5">
              <div className="text-xs font-bold text-[#e2e8f0]">
                {isEn ? 'Interface Language, Theme & Readability' : 'Arayüz Dili, Tema & Yazı Boyutu'}
              </div>
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => { setLang('tr'); setKitLang('both'); }}
                  className={`rounded-lg border px-3 py-1.5 font-bold ${lang === 'tr' ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] text-[#cbd5e1]'}`}
                >
                  🇹🇷 Türkçe
                </button>
                <button
                  type="button"
                  onClick={() => { setLang('en'); setKitLang('en'); }}
                  className={`rounded-lg border px-3 py-1.5 font-bold ${lang === 'en' ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] text-[#cbd5e1]'}`}
                >
                  🇬🇧 English
                </button>
                <button
                  type="button"
                  onClick={toggleTheme}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-[#334155] px-3 py-1.5 font-semibold text-[#e2e8f0] hover:border-[#f59e0b]"
                >
                  {theme === 'light' ? <Moon className="h-3.5 w-3.5 text-[#38bdf8]" /> : <Sun className="h-3.5 w-3.5 text-[#f59e0b]" />}
                  <span>{theme === 'light' ? (isEn ? 'Dark Theme' : 'Koyu Tema') : (isEn ? 'Light Theme' : 'Beyaz Tema')}</span>
                </button>
                <div className="inline-flex items-center gap-1 rounded-lg border border-[#334155] p-0.5">
                  {(['normal', 'large', 'xlarge'] as FontScaleMode[]).map((sc) => (
                    <button
                      key={sc}
                      type="button"
                      onClick={() => a11y.setFontScale(sc)}
                      className={`rounded px-2 py-1 text-[11px] font-bold ${a11y.fontScale === sc ? 'bg-[#f59e0b] text-[#0b1120]' : 'text-[#94a3b8]'}`}
                    >
                      {sc === 'normal' ? 'A' : sc === 'large' ? 'A+' : 'A++'}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            {/* Target USB / Disk Picker */}
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
                  <HardDrive className="h-4 w-4 text-[#38bdf8]" />
                  {isEn ? 'Select Target Drive / Folder for Archive' : 'Arşiv Kurulacak Hedef USB / Klasörü Seçin'}
                </div>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={drivesBusy}
                    onClick={loadDrives}
                    className="inline-flex items-center gap-1 rounded-lg border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[11px] font-semibold text-[#cbd5e1] hover:border-[#38bdf8]"
                  >
                    <RefreshCw className={`h-3 w-3 ${drivesBusy ? 'animate-spin' : ''}`} />
                    {isEn ? 'Scan Drives' : 'Diskleri Tara'}
                  </button>
                  <button
                    type="button"
                    disabled={browsing}
                    onClick={handleBrowse}
                    className="inline-flex items-center gap-1 rounded-lg border border-[#38bdf8]/45 bg-[#38bdf8]/10 px-2.5 py-1 text-[11px] font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/20"
                  >
                    <FolderOpen className="h-3 w-3" />
                    {browsing ? '...' : (isEn ? 'Pick Folder' : 'Klasör Seç')}
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 max-h-48 overflow-y-auto pr-1">
                {drives.map((d) => {
                  const active = d.is_active || d.path === snap.usb_root;
                  return (
                    <button
                      key={d.path}
                      type="button"
                      onClick={() => selectDrivePath(d.path)}
                      className={`rounded-xl border p-3 text-left transition ${
                        active
                          ? 'border-[#10b981] bg-[#10b981]/10'
                          : 'border-[#334155] bg-[#0b1120] hover:border-[#f59e0b]'
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-mono text-xs font-bold text-[#f8fafc] truncate">
                          {d.label || d.path}
                        </span>
                        <span className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-bold shrink-0 ${
                          d.has_marker || d.has_data
                            ? 'bg-[#38bdf8]/20 text-[#7bd0ff]'
                            : 'bg-[#f59e0b]/20 text-[#ffc174]'
                        }`}>
                          {d.has_marker ? (isEn ? 'Archive' : 'Kurulu') : d.has_data ? (isEn ? 'Partial' : 'Kısmi') : (isEn ? 'Fresh' : 'Yeni')}
                        </span>
                      </div>
                      <div className="mt-1 truncate font-mono text-[10px] text-[#94a3b8]">{d.path}</div>
                      <div className="mt-1 flex items-center justify-between font-mono text-[11px] text-[#cbd5e1]">
                        <span>
                          {d.fs || 'disk'} • {d.removable ? 'USB' : (isEn ? 'Local' : 'Dahili')}
                          {d.win_compat === 'linux_only' && <span className="ml-1 text-[#fca5a5]">({isEn ? 'Hidden on Win' : 'Win Görmez'})</span>}
                          {d.win_compat === 'full' && <span className="ml-1 text-[#56e5a9]">(Win+Linux ✓)</span>}
                        </span>
                        <span><b className="text-[#56e5a9]">{d.free_gb.toFixed(1)}</b> / {d.total_gb.toFixed(1)} GiB</span>
                      </div>
                    </button>
                  );
                })}
                {drives.length === 0 && (
                  <div className="col-span-full rounded-xl border border-[#334155] bg-[#0b1120] p-3 text-xs text-[#94a3b8]">
                    {isEn ? 'Active folder:' : 'Aktif hedef:'} <span className="font-mono text-[#7bd0ff]">{snap.usb_root || '—'}</span>
                  </div>
                )}
              </div>

              {driveMsg && (
                <div className="rounded-lg border border-[#10b981]/40 bg-[#10b981]/10 px-3 py-1.5 text-[11px] text-[#56e5a9]">
                  {driveMsg}
                </div>
              )}

              <div className="rounded-xl border border-[#f59e0b]/30 bg-[#f59e0b]/10 p-3 text-[11px] leading-relaxed text-[#ffc174]">
                <b>{isEn ? 'Active disk:' : 'Seçili hedef:'}</b>{' '}
                <span className="font-mono text-[#f8fafc] break-all">{snap.usb_root}</span> ({(snap.disk_total_gb || 0).toFixed(1)} GiB •{' '}
                {tierLabel(autoTier)}{recommendedGiB ? ` ≈ ${recommendedGiB.toFixed(1)} GiB` : ''})<br />
                <span className="text-[#e2e8f0]">
                  {isEn
                    ? 'Note: A “128 GB” USB label equals ~115 GiB usable binary space. When you plug in a new 2nd drive later, this wizard resets cleanly for that new drive.'
                    : 'Not: “128 GB” etiketli bir USB bellek işletim sisteminde ~115 GiB gerçek alan gösterir. Başka bir yeni 2. disk taktığınızda sihirbaz o diski sıfırdan kurulum olarak algılar.'}
                </span>
              </div>
            </div>
          </div>
        )}

        {/* Step 1: Purpose, Content Language & Kit Tier */}
        {step === 1 && (
          <div className="space-y-4">
            <div className="space-y-2">
              <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
                <Sparkles className="h-4 w-4 text-[#f59e0b]" />
                {isEn ? '1) What is the primary role of this disk?' : '1) Bu diskin ana kullanım amacı nedir?'}
              </div>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                {purposes.map((p) => {
                  const Icon = p.icon;
                  const active = purpose === p.id;
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => setPurpose(p.id)}
                      className={`rounded-xl border p-3 text-left transition ${
                        active ? 'border-[#f59e0b] bg-[#f59e0b]/10' : 'border-[#334155] bg-[#0b1120] hover:border-[#64748b]'
                      }`}
                    >
                      <div className="flex items-center gap-2">
                        <Icon className={`h-4 w-4 shrink-0 ${active ? 'text-[#f59e0b]' : 'text-[#94a3b8]'}`} />
                        <span className="text-xs font-bold text-[#f8fafc]">{p.title}</span>
                      </div>
                      <p className="mt-1 text-[11px] text-[#94a3b8] leading-snug">{p.desc}</p>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="space-y-1.5">
                <div className="flex items-center gap-1.5 text-xs font-bold text-[#e2e8f0]">
                  <Languages className="h-3.5 w-3.5 text-[#38bdf8]" />
                  {isEn ? 'Archive Content Language' : 'İçerik & Ansiklopedi Dili'}
                </div>
                <div className="grid grid-cols-3 gap-1.5">
                  {([
                    ['both', '🇹🇷+🇬🇧', 'TR+EN'],
                    ['tr', '🇹🇷', 'TR'],
                    ['en', '🇬🇧', 'EN'],
                  ] as const).map(([code, flag, label]) => (
                    <button
                      key={code}
                      type="button"
                      onClick={() => setKitLang(code)}
                      className={`rounded-lg border p-2 text-center text-xs font-bold transition ${
                        kitLang === code ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                      }`}
                    >
                      <div>{flag}</div>
                      <div className="text-[11px] mt-0.5">{label}</div>
                    </button>
                  ))}
                </div>
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-xs font-bold text-[#e2e8f0]">
                  <span>{isEn ? 'Kit Capacity Preset' : 'Hazır Paket Kapasitesi'}</span>
                  <span className="font-mono text-[10px] text-[#56e5a9]">
                    {isEn ? `Auto: ${tierLabel(autoTier)}` : `Önerilen: ${tierLabel(autoTier)}`}
                  </span>
                </div>
                <div className="grid grid-cols-4 gap-1.5">
                  {ALL_TIERS.map((tr) => {
                    const active = effectiveTier === tr;
                    const isAuto = tr === autoTier;
                    return (
                      <button
                        key={tr}
                        type="button"
                        onClick={() => setTierOverride(tr)}
                        className={`rounded-lg border py-2 text-[11px] font-mono font-bold transition ${
                          active
                            ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]'
                            : isAuto
                              ? 'border-[#10b981]/50 bg-[#0b1120] text-[#56e5a9]'
                              : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#64748b]'
                        }`}
                      >
                        {tierLabel(tr)}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>
          </div>
        )}

        {/* Step 2: Mandatory Runtimes (Whisper + Piper + Engines), AI & Download Method */}
        {step === 2 && (
          <div className="space-y-3.5">
            <div className="rounded-xl border border-[#10b981]/40 bg-[#0b1120] p-3.5 space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="text-xs font-bold text-[#56e5a9]">
                  {isEn ? 'Core Offline Engines (Auto-Installed Together)' : 'Otomatik & Eksiksiz Kurulacak Temel Motorlar'}
                </div>
                <span className="font-mono text-[10px] text-[#7bd0ff]">
                  {runtimeMissingIds.length === 0
                    ? (isEn ? 'All installed on this disk ✓' : 'Bu diskte hepsi hazır ✓')
                    : (isEn ? `${runtimeMissingIds.length} missing (~${snap.runtime?.missing_runtime_mb || 0} MB)` : `${runtimeMissingIds.length} eksik otomatik kurulacak (~${snap.runtime?.missing_runtime_mb || 0} MB)`)}
                </span>
              </div>
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                {runtimeChecks.map((rc) => (
                  <div
                    key={rc.label}
                    className={`flex items-center justify-between rounded-lg border px-2.5 py-1.5 text-[11px] ${
                      rc.ok ? 'border-[#10b981]/30 bg-[#10b981]/10 text-[#6ee7b7]' : 'border-[#334155] bg-[#111827] text-[#cbd5e1]'
                    }`}
                  >
                    <span className="truncate">{rc.label}</span>
                    <span className="font-mono text-[10px] font-bold shrink-0">
                      {rc.ok ? '✓ Ready' : (isEn ? '+ Auto' : '+ Oto Kur')}
                    </span>
                  </div>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <button
                type="button"
                onClick={() => setWantAi((v) => !v)}
                className={`rounded-xl border p-3 text-left flex items-start justify-between gap-2 transition ${
                  wantAi ? 'border-[#10b981] bg-[#10b981]/10' : 'border-[#334155] bg-[#0b1120]'
                }`}
              >
                <div>
                  <div className="flex items-center gap-1.5 text-xs font-bold text-[#f8fafc]">
                    <Bot className="h-4 w-4 text-[#56e5a9]" />
                    {isEn ? 'Local AI Chat Models' : 'Yerel Yapay Zeka Modelleri'}
                  </div>
                  <p className="mt-1 text-[11px] text-[#94a3b8]">
                    {isEn ? 'Qwen & MedGemma GGUF offline assistant.' : 'Qwen ve MedGemma çevrimdışı uzman AI modelleri.'}
                  </p>
                </div>
                <span className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-bold ${wantAi ? 'bg-[#10b981] text-[#0b1120]' : 'bg-[#334155] text-[#94a3b8]'}`}>
                  {wantAi ? (isEn ? 'YES' : 'EVET') : (isEn ? 'NO' : 'HAYIR')}
                </span>
              </button>

              <button
                type="button"
                onClick={() => setWantVoice((v) => !v)}
                className={`rounded-xl border p-3 text-left flex items-start justify-between gap-2 transition ${
                  wantVoice ? 'border-[#38bdf8] bg-[#38bdf8]/10' : 'border-[#334155] bg-[#0b1120]'
                }`}
              >
                <div>
                  <div className="flex items-center gap-1.5 text-xs font-bold text-[#f8fafc]">
                    <Mic className="h-4 w-4 text-[#7bd0ff]" />
                    {isEn ? 'Whisper STT + Piper TTS' : 'Sesli Konuşma & Okuma'}
                  </div>
                  <p className="mt-1 text-[11px] text-[#94a3b8]">
                    {isEn ? 'Offline speech recognition & aloud narration.' : 'Whisper mikrofon algılama + Piper sesli yanıt.'}
                  </p>
                </div>
                <span className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-bold ${wantVoice ? 'bg-[#38bdf8] text-[#0b1120]' : 'bg-[#334155] text-[#94a3b8]'}`}>
                  {wantVoice ? (isEn ? 'YES' : 'EVET') : (isEn ? 'NO' : 'HAYIR')}
                </span>
              </button>
            </div>

            {/* Download Method Choice: Direct HTTP vs Torrent P2P */}
            <div className="space-y-1.5">
              <div className="flex items-center gap-1.5 text-xs font-bold text-[#e2e8f0]">
                <Wifi className="h-3.5 w-3.5 text-[#f59e0b]" />
                {isEn ? 'Download Transport Method' : 'İndirme Motoru Tercihi'}
              </div>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <button
                  type="button"
                  onClick={() => setDlMethod('direct')}
                  className={`rounded-xl border p-3 text-left transition ${
                    dlMethod === 'direct' ? 'border-[#f59e0b] bg-[#f59e0b]/10' : 'border-[#334155] bg-[#0b1120]'
                  }`}
                >
                  <div className="text-xs font-bold text-[#f8fafc]">{isEn ? 'Direct HTTPS + Mirrors' : 'Doğrudan HTTPS + Ayna Sunucular'}</div>
                  <div className="mt-0.5 text-[11px] text-[#94a3b8]">
                    {isEn ? 'Recommended for restrictive networks; auto-retries mirrors.' : 'Standart kurumsal/ev ağları için kararlı çoklu ayna indirmesi.'}
                  </div>
                </button>
                <button
                  type="button"
                  onClick={() => setDlMethod('torrent')}
                  className={`rounded-xl border p-3 text-left transition ${
                    dlMethod === 'torrent' ? 'border-[#f59e0b] bg-[#f59e0b]/10' : 'border-[#334155] bg-[#0b1120]'
                  }`}
                >
                  <div className="text-xs font-bold text-[#f8fafc]">{isEn ? 'Built-in Torrent P2P + Fallback' : 'Dahili Torrent P2P + Otomatik HTTP'}</div>
                  <div className="mt-0.5 text-[11px] text-[#94a3b8]">
                    {isEn ? 'Uses P2P peers for huge Kiwix ZIM files; non-torrent files use HTTP.' : 'Büyük Kiwix ZIM dosyalarını P2P hızıyla çeker; .torrent olmayanlar HTTP kullanır.'}
                  </div>
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Step 3: Summary & One-Click Launch */}
        {step === STEP_COUNT - 1 && (
          <div className="space-y-3">
            <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
              <CheckCircle2 className="h-4 w-4 text-[#56e5a9]" />
              {isEn ? '4) Confirm & Start Complete Disk Setup' : '4) Onayla ve Tüm Kurulumu Başlat'}
            </div>
            <div className="rounded-xl border border-[#334155] bg-[#0b1120] p-4 space-y-2 text-xs text-[#cbd5e1]">
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Target Path' : 'Hedef Disk Yolu'}</span>
                <span className="font-mono text-[#7bd0ff] truncate max-w-[60%] text-right" title={snap.usb_root}>{snap.usb_root}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Capacity' : 'Disk Kapasitesi'}</span>
                <span className="font-mono text-[#56e5a9]">{snap.disk_total_gb.toFixed(1)} GiB ({isEn ? 'free' : 'boş'} {snap.disk_free_gb.toFixed(1)} GiB)</span>
              </div>
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Selected Kit' : 'Seçilen Paket'}</span>
                <span className="font-mono font-bold text-[#ffc174]">{tierLabel(effectiveTier)} • {kitLang === 'both' ? 'TR+EN' : kitLang.toUpperCase()}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Purpose' : 'Amaç'}</span>
                <span className="font-semibold">{purposes.find((p) => p.id === purpose)?.title}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Engines & Voice' : 'Motorlar, AI & Ses'}</span>
                <span className="font-semibold">
                  {wantAi ? (isEn ? 'AI Chat + ' : 'AI Sohbet + ') : ''}
                  {wantVoice ? 'Whisper + Piper' : (isEn ? 'Core Tools Only' : 'Yalnızca Temel Motorlar')}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span>{isEn ? 'Download Engine' : 'İndirme Motoru'}</span>
                <span className="font-mono font-bold text-[#7bd0ff]">{dlMethod === 'torrent' ? 'Torrent P2P' : 'Direct HTTP'}</span>
              </div>
              {preset && (
                <div className="flex justify-between gap-2 border-t border-[#1e293b] pt-2">
                  <span>{isEn ? 'Total Kit Download' : 'Kurulacak Arşiv & Araçlar'}</span>
                  <span className="font-mono font-bold text-[#56e5a9]">
                    {fmtMb(preset.missing_mb || 0)} ({preset.missing_ids.length} {isEn ? 'packages' : 'paket'})
                  </span>
                </div>
              )}
            </div>
            {err && <div className="rounded border border-[#ef4444]/40 bg-[#ef4444]/10 px-3 py-2 text-[11px] text-[#ffb4ab]">{err}</div>}
            <p className="text-[11px] text-[#94a3b8]">
              {isEn
                ? 'Downloads run in parallel on the Setup screen and save safely with SHA-256 verification. Connecting another fresh USB later treats it independently.'
                : 'İndirmeler Kurulum ekranında canlı takip edilir, disk etiketlenir ve her USB birbirinden bağımsız saklanır.'}
            </p>
          </div>
        )}

        {/* Footer Navigation */}
        {step < STEP_COUNT - 1 ? (
          <div className="flex items-center justify-between gap-2 border-t border-[#1e293b] pt-4">
            <button
              type="button"
              disabled={step === 0}
              onClick={() => setStep((s) => Math.max(0, s - 1))}
              className="flex items-center gap-1.5 rounded-lg border border-[#334155] px-3 py-2 text-xs font-semibold text-[#cbd5e1] hover:border-[#64748b] disabled:opacity-30"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              {isEn ? 'Back' : 'Geri'}
            </button>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => finish()}
                className="rounded-lg px-2 py-2 text-xs font-semibold text-[#94a3b8] hover:text-[#f8fafc]"
              >
                {isEn ? 'Skip for now' : 'Şimdi değil'}
              </button>
              <button
                type="button"
                autoFocus
                onClick={() => setStep((s) => Math.min(STEP_COUNT - 1, s + 1))}
                className="flex items-center gap-1.5 rounded-lg bg-[#f59e0b] px-4 py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
              >
                {isEn ? 'Next' : 'İleri'}
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#1e293b] pt-4">
            <button
              type="button"
              disabled={busy}
              onClick={() => setStep((s) => Math.max(0, s - 1))}
              className="flex items-center gap-1.5 rounded-lg border border-[#334155] px-3 py-2 text-xs font-semibold text-[#cbd5e1] hover:border-[#64748b] disabled:opacity-40"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              {isEn ? 'Back' : 'Geri'}
            </button>
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => finish()}
                className="rounded-lg px-3 py-2 text-xs font-semibold text-[#94a3b8] hover:text-[#f8fafc] disabled:opacity-40"
              >
                {isEn ? 'Later' : 'Daha Sonra'}
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={startInstall}
                className="flex items-center gap-1.5 rounded-lg bg-[#f59e0b] px-5 py-2.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
              >
                <Download className="h-4 w-4" />
                {busy ? (isEn ? 'Starting…' : 'Başlatılıyor…') : (isEn ? 'Start Full Setup' : 'Eksiksiz Kurulumu Başlat')}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
