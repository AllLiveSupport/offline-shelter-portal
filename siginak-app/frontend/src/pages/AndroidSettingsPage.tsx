import { useEffect, useState } from 'react';
import {
  Activity, BookMarked, CheckCircle2, Copy, Download, Eye, FolderCog, Globe, HardDrive, Monitor, Power,
  RefreshCw, Save, ShieldCheck, Smartphone, Trash2
} from 'lucide-react';
import { QrCanvas } from '../components/QrCanvas';
import { useLang, type Lang } from '../i18n';
import type { CleanupCandidate, PageId, SystemSnapshot } from '../types';

export function AndroidSettingsPage({
  snap,
  onNavigate,
  onSafeEject,
  onRefresh,
}: {
  snap: SystemSnapshot;
  onNavigate: (p: PageId) => void;
  onSafeEject: () => void;
  onRefresh: () => void;
}) {
  const { lang, setLang, t } = useLang();
  const [candidates, setCandidates] = useState<CleanupCandidate[]>([]);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [shaTarget, setShaTarget] = useState('02_HARITALAR_VE_POI/Web_Harita/data/turkey_vector.pmtiles');
  const [expectedSha, setExpectedSha] = useState('');
  const [shaResult, setShaResult] = useState('');
  const [shaBusy, setShaBusy] = useState(false);
  const [cleanMsg, setCleanMsg] = useState('');

  const [winMode, setWinMode] = useState<'frameless' | 'system'>(snap.window_mode || 'frameless');
  const [autoWorkers, setAutoWorkers] = useState<boolean>(snap.auto_start_workers ?? true);
  const [autoAi, setAutoAi] = useState<boolean>(snap.auto_start_ai ?? true);
  const [autoRepair, setAutoRepair] = useState<boolean>(snap.auto_repair_runtimes ?? true);
  const [saveMsg, setSaveMsg] = useState('');
  const [diskStateInfo, setDiskStateInfo] = useState<any>(null);
  const [diskBusy, setDiskBusy] = useState(false);
  const [syncInfo, setSyncInfo] = useState<any>(null);
  const [peerUrl, setPeerUrl] = useState('');
  const [peerPin, setPeerPin] = useState('');
  const [syncDir, setSyncDir] = useState<'bidirectional' | 'pull' | 'push'>('bidirectional');
  const [syncBusy, setSyncBusy] = useState(false);
  const [syncMsg, setSyncMsg] = useState('');

  const loadDiskSummary = async () => {
    try {
      const [r, sr] = await Promise.all([
        fetch('/api/disk-state'),
        fetch('/api/sync/status').catch(() => null),
      ]);
      if (r.ok) setDiskStateInfo(await r.json());
      if (sr && sr.ok) setSyncInfo(await sr.json());
    } catch {}
  };

  const runPeerSync = async () => {
    if (!peerUrl.trim() || !peerPin.trim() || syncBusy) return;
    setSyncBusy(true);
    setSyncMsg('');
    try {
      const r = await fetch('/api/sync/peer', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          peer_url: peerUrl.trim(),
          pin: peerPin.trim(),
          direction: syncDir,
        }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        const pN = (j.pulled || []).length;
        const uN = (j.pushed || []).length;
        const mN = (j.merged || []).length;
        const sN = j.skipped_identical || 0;
        const pinN = j.pins_synced || 0;
        setSyncMsg(
          lang === 'en'
            ? `Sync done: ${pN} pulled, ${uN} pushed, ${mN} merged, ${pinN} pins, ${sN} identical skipped.`
            : `Senkron tamamlandı: ${pN} çekildi, ${uN} gönderildi, ${mN} birleştirildi, ${pinN} harita pini, ${sN} aynı dosya atlandı.`
        );
        loadDiskSummary();
        window.dispatchEvent(new CustomEvent('siginak-sync'));
        onRefresh();
      } else {
        setSyncMsg(j.error || (lang === 'en' ? 'Peer sync failed' : 'Eş senkronu başarısız'));
      }
    } catch (e: any) {
      setSyncMsg(String(e?.message || e));
    } finally {
      setSyncBusy(false);
    }
  };

  useEffect(() => {
    loadDiskSummary();
    scan();
  }, [snap.usb_root]);

  useEffect(() => {
    const onRef = () => {
      loadDiskSummary();
      scan();
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, []);

  const saveFullStateToDisk = async () => {
    setDiskBusy(true);
    try {
      await saveSettings();
      let triage_cases: any[] | undefined;
      let gobag_checks: any | undefined;
      let custom_pins: any[] | undefined;
      try {
        const tc = JSON.parse(localStorage.getItem('siginak_triage_cases') || 'null');
        if (Array.isArray(tc)) triage_cases = tc;
      } catch {}
      try {
        const gb = JSON.parse(localStorage.getItem('siginak_gobag_checked') || 'null');
        if (Array.isArray(gb)) gobag_checks = gb;
      } catch {}
      try {
        const cp = JSON.parse(localStorage.getItem('siginak_custom_pins') || 'null');
        if (Array.isArray(cp)) custom_pins = cp;
      } catch {}

      const r = await fetch('/api/disk-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          create_marker: true,
          triage_cases,
          gobag_checks,
          custom_pins,
        }),
      });
      const j = await r.json();
      if (j.ok) {
        setSaveMsg(
          lang === 'en'
            ? `Snapshot saved to disk (${j.summary?.state_dir || 'SIGINAK_DURUM'}). Portable across PCs!`
            : `Şu anki tüm durum diske kaydedildi (${j.summary?.state_dir || 'SIGINAK_DURUM'}). Başka bilgisayarda diski açınca otomatik tanınır!`
        );
        loadDiskSummary();
        window.dispatchEvent(new CustomEvent('siginak-sync'));
        onRefresh();
      }
    } catch {}
    setDiskBusy(false);
  };

  const restoreStateFromDisk = async () => {
    setDiskBusy(true);
    try {
      const r = await fetch('/api/disk-state/load', { method: 'POST' });
      const j = await r.json();
      if (j.ok) {
        if (Array.isArray(j.triage_cases)) {
          localStorage.setItem('siginak_triage_cases', JSON.stringify(j.triage_cases));
        }
        if (Array.isArray(j.gobag_checks) || (j.gobag_checks && typeof j.gobag_checks === 'object')) {
          localStorage.setItem('siginak_gobag_checked', JSON.stringify(j.gobag_checks));
        }
        if (Array.isArray(j.custom_pins)) {
          localStorage.setItem('siginak_custom_pins', JSON.stringify(j.custom_pins));
        }
        if (j.profile?.lang === 'tr' || j.profile?.lang === 'en') {
          setLang(j.profile.lang);
        }
        setSaveMsg(
          j.has_saved_profile
            ? (lang === 'en' ? 'Saved disk profile restored!' : 'Diskteki kayıtlı profil, triyaj, çanta ve ayarlar yüklendi!')
            : (lang === 'en' ? 'No saved profile found on this disk yet.' : 'Bu diskte henüz kayıtlı SIGINAK_DURUM profili yok; dilerseniz şimdi kaydedebilirsiniz.')
        );
        loadDiskSummary();
        window.dispatchEvent(new CustomEvent('siginak-sync'));
        onRefresh();
      }
    } catch {}
    setDiskBusy(false);
  };

  const [extraRoots, setExtraRoots] = useState<string[]>(snap.extra_archive_roots || []);
  const [newExtraRoot, setNewExtraRoot] = useState('');
  const [extraBusy, setExtraBusy] = useState(false);

  useEffect(() => {
    setWinMode(snap.window_mode || 'frameless');
    setAutoWorkers(snap.auto_start_workers ?? true);
    setAutoAi(snap.auto_start_ai ?? true);
    setAutoRepair(snap.auto_repair_runtimes ?? true);
    setExtraRoots(snap.extra_archive_roots || []);
  }, [snap.window_mode, snap.auto_start_workers, snap.auto_start_ai, snap.auto_repair_runtimes, snap.extra_archive_roots]);

  const scan = async () => {
    try {
      const r = await fetch('/api/cleanup/scan');
      const j = await r.json();
      setCandidates(j.candidates || []);
    } catch {}
  };

  const saveSettings = async (
    patch?: Partial<{
      lang: Lang;
      window_mode: 'frameless' | 'system';
      auto_start_workers: boolean;
      auto_start_ai: boolean;
      auto_repair_runtimes: boolean;
      extra_archive_roots: string[];
    }>
  ) => {
    const payload = {
      lang: patch?.lang ?? lang,
      window_mode: patch?.window_mode ?? winMode,
      auto_start_workers: patch?.auto_start_workers ?? autoWorkers,
      auto_start_ai: patch?.auto_start_ai ?? autoAi,
      auto_repair_runtimes: patch?.auto_repair_runtimes ?? autoRepair,
      extra_archive_roots: patch?.extra_archive_roots ?? extraRoots,
    };
    const r = await fetch('/api/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    if (r.ok) {
      setSaveMsg(t.settings.savedMsg);
      setTimeout(() => setSaveMsg(''), 2500);
      onRefresh();
    }
  };

  const addExtraRootPath = async (rawPath: string) => {
    const clean = rawPath.trim();
    if (!clean) return;
    if (extraRoots.includes(clean)) {
      setNewExtraRoot('');
      return;
    }
    const next = [...extraRoots, clean];
    setExtraRoots(next);
    setNewExtraRoot('');
    await saveSettings({ extra_archive_roots: next });
  };

  const browseExtraRoot = async () => {
    setExtraBusy(true);
    try {
      const r = await fetch('/api/usb/browse', { method: 'POST' });
      const j = await r.json();
      if (j.ok && j.path) {
        await addExtraRootPath(j.path);
      }
    } catch {}
    setExtraBusy(false);
  };

  const removeExtraRoot = async (pathToRemove: string) => {
    const next = extraRoots.filter((p) => p !== pathToRemove);
    setExtraRoots(next);
    await saveSettings({ extra_archive_roots: next });
  };

  const runClean = async () => {
    if (!checked.size) return;
    if (!confirm(lang === 'en' ? 'Permanently delete selected redundant archives?' : 'Seçili kopya/kullanılmayan dosyalar silinsin mi?')) return;
    const r = await fetch('/api/cleanup/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ids: Array.from(checked) }),
    });
    const j = await r.json();
    setCleanMsg(`${(j.freed_bytes / 1048576).toFixed(1)} MB freed.`);
    setChecked(new Set());
    scan();
    onRefresh();
  };

  const verifySha = async () => {
    setShaBusy(true);
    setShaResult('SHA-256...');
    try {
      const r = await fetch(`/api/verify?rel=${encodeURIComponent(shaTarget)}`);
      const j = await r.json();
      setShaResult(j.sha256 ? `SHA-256: ${j.sha256}` : `Error: ${j.error}`);
    } catch (e) {
      setShaResult(`${e}`);
    }
    setShaBusy(false);
  };

  return (
    <div className="space-y-4">
      {/* Standalone Page Quick Shortcuts */}
      <div className="rounded-lg border border-[#334155] bg-[#0b1120] p-3 flex flex-wrap items-center justify-between gap-2 text-xs">
        <span className="font-semibold text-[#94a3b8]">
          {lang === 'en' ? 'Dedicated System Sub-Pages:' : 'Ayrılmış Sistem Sayfaları:'}
        </span>
        <div className="flex flex-wrap gap-2">
          <button type="button" onClick={() => onNavigate('kiosk_a11y')} className="rounded-md border border-[#f59e0b]/45 bg-[#f59e0b]/10 px-2.5 py-1 font-semibold text-[#ffc174] hover:bg-[#f59e0b]/20">
            <Eye className="inline h-3.5 w-3.5 mr-1" />{lang === 'en' ? 'Accessibility & Kiosk PIN' : 'Erişilebilirlik & Kiosk PIN'}
          </button>
          <button type="button" onClick={() => onNavigate('diag_report')} className="rounded-md border border-[#38bdf8]/45 bg-[#38bdf8]/10 px-2.5 py-1 font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/20">
            <Activity className="inline h-3.5 w-3.5 mr-1" />{lang === 'en' ? 'Disk Diagnostics (PDF)' : 'Teşhis Raporu (PDF)'}
          </button>
          <button type="button" onClick={() => onNavigate('disk_clone')} className="rounded-md border border-[#10b981]/45 bg-[#10b981]/10 px-2.5 py-1 font-semibold text-[#56e5a9] hover:bg-[#10b981]/20">
            <Copy className="inline h-3.5 w-3.5 mr-1" />{lang === 'en' ? 'USB Clone & Signed Bundle' : 'Disk Klon & İmzalı Paket'}
          </button>
          <button type="button" onClick={() => onNavigate('credits')} className="rounded-md border border-[#334155] bg-[#111827] px-2.5 py-1 font-semibold text-[#e2e8f0] hover:border-[#38bdf8]">
            <BookMarked className="inline h-3.5 w-3.5 mr-1 text-[#38bdf8]" />{lang === 'en' ? 'Credits & Attributions' : 'Kaynakça & Teşekkür'}
          </button>
        </div>
      </div>

      {/* Top Banner */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-bold text-[#f8fafc]">{t.settings.title}</h2>
          <p className="text-xs text-[#94a3b8]">{t.settings.subtitle}</p>
        </div>
        {saveMsg && (
          <span className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-1 font-mono text-xs text-[#56e5a9]">
            {saveMsg}
          </span>
        )}
      </div>

      {/* Application Preferences */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-4 lg:col-span-6">
          <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
            <Globe className="h-4 w-4 text-[#f59e0b]" />
            <span>{t.settings.langLabel}</span>
          </div>
          <p className="text-xs text-[#94a3b8]">{t.settings.langDesc}</p>
          <div className="grid grid-cols-2 gap-2.5">
            {([
              ['tr', '🇹🇷 Türkçe (TR)', 'Varsayılan tam Türkçe arayüz'],
              ['en', '🇬🇧 English (EN)', 'Full English interface'],
            ] as const).map(([code, label, desc]) => (
              <button
                key={code}
                onClick={() => {
                  setLang(code);
                  saveSettings({ lang: code });
                }}
                className={`rounded-lg border p-3 text-left transition ${
                  lang === code
                    ? 'border-[#f59e0b] bg-[#f59e0b]/15 text-[#ffc174]'
                    : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'
                }`}
              >
                <div className="text-xs font-bold">{label}</div>
                <div className="mt-0.5 text-[11px] text-[#94a3b8]">{desc}</div>
              </button>
            ))}
          </div>

          <div className="border-t border-[#1e293b] pt-3 space-y-2.5">
            <div className="flex items-center gap-2 font-bold text-xs text-[#f8fafc]">
              <Monitor className="h-4 w-4 text-[#38bdf8]" />
              <span>{t.settings.winModeLabel}</span>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <button
                onClick={() => {
                  setWinMode('frameless');
                  saveSettings({ window_mode: 'frameless' });
                }}
                className={`rounded border p-2.5 text-left text-xs ${
                  winMode === 'frameless'
                    ? 'border-[#10b981] bg-[#10b981]/15 text-[#56e5a9]'
                    : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                }`}
              >
                {t.settings.winModeFrameless}
              </button>
              <button
                onClick={() => {
                  setWinMode('system');
                  saveSettings({ window_mode: 'system' });
                }}
                className={`rounded border p-2.5 text-left text-xs ${
                  winMode === 'system'
                    ? 'border-[#10b981] bg-[#10b981]/15 text-[#56e5a9]'
                    : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                }`}
              >
                {t.settings.winModeSystem}
              </button>
            </div>
          </div>

          <div className="border-t border-[#1e293b] pt-3 space-y-2 text-xs">
            <label className="flex items-center gap-2.5 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={autoWorkers}
                onChange={(e) => setAutoWorkers(e.target.checked)}
                className="accent-[#f59e0b]"
              />
              <span className="text-[#e2e8f0]">{t.settings.autoStartWorkers}</span>
            </label>
            <label className="flex items-center gap-2.5 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={autoAi}
                onChange={(e) => setAutoAi(e.target.checked)}
                className="accent-[#f59e0b]"
              />
              <span className="text-[#e2e8f0]">{t.settings.autoStartAi}</span>
            </label>
            <label className="flex items-center gap-2.5 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={autoRepair}
                onChange={(e) => setAutoRepair(e.target.checked)}
                className="accent-[#10b981]"
              />
              <span className="text-[#e2e8f0]">{t.settings.autoRepairRuntimes}</span>
            </label>
            <button
              onClick={() => saveSettings()}
              className="w-full rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
            >
              <Save className="inline h-3.5 w-3.5 mr-1" />{t.settings.saveBtn}
            </button>
          </div>
        </div>

        {/* Disk Path, Temp Isolation, SHA-256 & Safe Eject */}
        <div className="space-y-4 lg:col-span-6">
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 text-xs">
            <div className="flex items-center justify-between">
              <div className="font-bold text-sm text-[#f8fafc]">
                <FolderCog className="inline h-4 w-4 mr-1.5 text-[#38bdf8]" />{t.settings.activeRootLabel}
              </div>
              <button
                onClick={() => onNavigate('setup')}
                className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-3 py-1 font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
              >
                {t.settings.changeRootBtn}
              </button>
            </div>
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 font-mono text-[11px] text-[#7bd0ff] break-all">
              {snap.usb_root}
            </div>
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-2">
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[#cbd5e1]">
                  {lang === 'en' ? 'Secondary / Overflow Archive Folders (Multi-Disk)' : 'Ek / Taşma Arşiv Klasörleri (Çoklu Disk)'}
                </span>
                <span className="font-mono text-[10px] text-[#7bd0ff]">{extraRoots.length}</span>
              </div>
              <p className="text-[11px] text-[#94a3b8] leading-relaxed">
                {lang === 'en'
                  ? 'Add folders on NVMe/HDD or secondary drives to store large AI models, World maps (~40 GB), PDFs, and ZIMs seamlessly alongside your main USB drive.'
                  : 'Ana USB diskinize sığmayan büyük AI modelleri, Dünya Haritası (~40 GB), ZIM ve PDF paketleri için ek disk klasörleri tanımlayın; portal tümünü tek havuzdan tarar.'}
              </p>
              <div className="flex gap-1.5">
                <input
                  value={newExtraRoot}
                  onChange={(e) => setNewExtraRoot(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') addExtraRootPath(newExtraRoot);
                  }}
                  placeholder={lang === 'en' ? '/path/to/overflow/archive' : '/ek/disk/siginak-arsiv yolu...'}
                  className="flex-1 rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[11px] text-[#f8fafc]"
                />
                <button
                  onClick={() => addExtraRootPath(newExtraRoot)}
                  disabled={!newExtraRoot.trim()}
                  className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2.5 py-1 font-semibold text-[#56e5a9] disabled:opacity-40"
                >
                  {lang === 'en' ? 'Add' : 'Ekle'}
                </button>
                <button
                  onClick={browseExtraRoot}
                  disabled={extraBusy}
                  className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-2.5 py-1 font-semibold text-[#7bd0ff] disabled:opacity-40"
                >
                  {lang === 'en' ? 'Browse…' : 'Gözat…'}
                </button>
              </div>
              {extraRoots.length > 0 && (
                <div className="space-y-1">
                  {extraRoots.map((er) => (
                    <div key={er} className="flex items-center justify-between gap-2 rounded border border-[#1e293b] bg-[#111827] px-2 py-1 font-mono text-[10px]">
                      <span className="truncate text-[#7bd0ff]" title={er}>{er}</span>
                      <button
                        onClick={() => removeExtraRoot(er)}
                        className="shrink-0 rounded border border-[#ef4444]/40 px-1.5 py-0.5 text-[#fca5a5] hover:bg-[#ef4444]/20"
                      >
                        {lang === 'en' ? 'Remove' : 'Kaldır'}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
            <div className="flex flex-wrap gap-2 text-[11px]">
              <span className={`rounded border px-2 py-0.5 font-mono ${snap.marker_present ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#56e5a9]' : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'}`}>
                {snap.marker_present ? 'SIGINAK_DISK.json ✓' : (lang === 'en' ? 'SIGINAK_DISK.json Missing' : 'SIGINAK_DISK.json Yok')}
              </span>
              <span className="rounded border border-[#10b981]/30 bg-[#10b981]/10 px-2 py-0.5 font-mono text-[#56e5a9]">
                Temp: {snap.temp_dir} ✓
              </span>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-2">
              <div className="font-semibold text-[#cbd5e1]"><ShieldCheck className="inline h-3.5 w-3.5 mr-1 text-[#38bdf8]" />{t.settings.shaTitle}</div>
              <div className="flex gap-1.5">
                <input value={shaTarget} onChange={(e) => setShaTarget(e.target.value)} className="flex-1 rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[11px] text-[#f8fafc]" />
                <button onClick={verifySha} disabled={shaBusy} className="rounded bg-[#38bdf8] px-3 py-1 font-bold text-[#0b1120]">{t.settings.verifyBtn}</button>
              </div>
              <input
                value={expectedSha}
                onChange={(e) => setExpectedSha(e.target.value)}
                placeholder={lang === 'en' ? 'Optional expected SHA-256 to compare...' : 'İsteğe bağlı karşılaştırılacak SHA-256 özeti...'}
                className="w-full rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[10px] text-[#cbd5e1]"
              />
              {shaResult && (
                <div className="space-y-1">
                  <div className="font-mono text-[10px] text-[#56e5a9] break-all"><CheckCircle2 className="inline h-3 w-3 mr-1" />{shaResult}</div>
                  {expectedSha.trim() && shaResult.startsWith('SHA-256: ') && (() => {
                    const actual = shaResult.slice(9).trim().toLowerCase();
                    const exp = expectedSha.trim().toLowerCase();
                    const match = actual === exp;
                    return (
                      <div className={`font-mono text-[10px] font-bold ${match ? 'text-[#56e5a9]' : 'text-[#fca5a5]'}`}>
                        {match
                          ? (lang === 'en' ? '✓ SHA-256 MATCH VERIFIED' : '✓ SHA-256 EŞLEŞMESİ DOĞRULANDI')
                          : (lang === 'en' ? '✕ SHA-256 MISMATCH!' : '✕ SHA-256 UYUŞMAZLIĞI!')}
                      </div>
                    );
                  })()}
                </div>
              )}
            </div>

            <div className="rounded border border-[#10b981]/35 bg-[#0b1120] p-3 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="font-bold text-[#56e5a9]">
                  <HardDrive className="inline h-3.5 w-3.5 mr-1.5" />
                  {lang === 'en' ? 'Portable Disk State Snapshot (SIGINAK_DURUM)' : 'Taşınabilir Disk Durum Kaydı (SIGINAK_DURUM)'}
                </div>
                <span className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${diskStateInfo?.has_saved_profile ? 'bg-[#10b981]/20 text-[#56e5a9]' : 'bg-[#334155] text-[#cbd5e1]'}`}>
                  {diskStateInfo?.has_saved_profile ? (lang === 'en' ? 'SAVED STATE ✓' : 'KAYIT VAR ✓') : (lang === 'en' ? 'NEW DISK' : 'YENİ DİSK')}
                </span>
              </div>
              <p className="text-[11px] text-[#94a3b8] leading-relaxed">
                {lang === 'en'
                  ? 'All settings, AI config, triage records, Go-Bag checkmarks, tasks & journal live directly inside your disk so switching PCs or losing OS install never loses your data.'
                  : 'Uygulama bozulsa veya diski başka bir bilgisayara taksanız dahi tüm ayarlar, görevler, günlük, triyaj kayıtları ve çanta durumu doğrudan harddiskinizde/USB’nizde saklanır.'}
              </p>
              {diskStateInfo?.summary?.saved_at && (
                <div className="font-mono text-[10px] text-[#7bd0ff]">
                  {lang === 'en' ? 'Last Saved' : 'Son Kayıt'}: {new Date(diskStateInfo.summary.saved_at * 1000).toLocaleString(lang === 'en' ? 'en-US' : 'tr-TR')} • {lang === 'en' ? 'Folder' : 'Klasör'}: {diskStateInfo.state_dir}
                </div>
              )}
              <div className="flex flex-wrap gap-2">
                <button
                  onClick={saveFullStateToDisk}
                  disabled={diskBusy}
                  className="flex-1 rounded bg-[#10b981] py-2 px-3 font-bold text-[#0b1120] hover:bg-[#34d399] disabled:opacity-50"
                >
                  <Save className="inline h-3.5 w-3.5 mr-1" />
                  {lang === 'en' ? 'Save Current State to Disk' : 'Şu Anki Durumu Diske Kaydet'}
                </button>
                <button
                  onClick={restoreStateFromDisk}
                  disabled={diskBusy}
                  className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 py-2 px-3 font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/25 disabled:opacity-50"
                >
                  <RefreshCw className={`inline h-3.5 w-3.5 mr-1 ${diskBusy ? 'animate-spin' : ''}`} />
                  {lang === 'en' ? 'Load From Disk' : 'Diskten Yükle / Tanı'}
                </button>
              </div>
            </div>

            <div className="rounded border border-[#38bdf8]/35 bg-[#0b1120] p-3 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="font-bold text-[#7bd0ff]">
                  <RefreshCw className="inline h-3.5 w-3.5 mr-1.5" />
                  {lang === 'en' ? 'LAN P2P Disk Delta Sync (Syncthing-Style)' : 'Yerel LAN P2P Disk Eşitleme (Syncthing Tarzı)'}
                </div>
                <span className="rounded bg-[#38bdf8]/15 px-2 py-0.5 font-mono text-[10px] text-[#7bd0ff]">
                  {syncInfo ? `${syncInfo.file_count} ${lang === 'en' ? 'files' : 'dosya'} • ${(syncInfo.total_bytes / 1024).toFixed(0)} KB` : '...'}
                </span>
              </div>
              <p className="text-[11px] text-[#94a3b8] leading-relaxed">
                {lang === 'en'
                  ? 'PIN-paired delta sync between two offline SIĞINAK disks on the same LAN/Hotspot for SIGINAK_DURUM/, encrypted .sgvault vaults, notes, and map pins.'
                  : 'Aynı Wi-Fi/Hotspot ağındaki iki SIĞINAK diski arasında SIGINAK_DURUM/, şifreli .sgvault kasaları, günlük notları ve harita pinlerini PIN onayıyla eşitleyin.'}
              </p>
              {syncInfo && (
                <div className="flex flex-wrap gap-2 font-mono text-[10px] text-[#cbd5e1]">
                  <span className="rounded border border-[#334155] bg-[#111827] px-2 py-1">
                    {lang === 'en' ? 'This Node' : 'Bu Disk Adresi'}: <b className="text-[#7bd0ff]">{syncInfo.lan_sync_url}</b>
                  </span>
                  <span className="rounded border border-[#334155] bg-[#111827] px-2 py-1">
                    {lang === 'en' ? 'Local PIN' : 'Eşleşme PIN'}: <b className="text-[#fbbf24]">{syncInfo.pairing_pin}</b>
                  </span>
                </div>
              )}
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-12">
                <input
                  value={peerUrl}
                  onChange={(e) => setPeerUrl(e.target.value)}
                  placeholder="http://192.168.1.42:8080"
                  className="sm:col-span-5 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-mono text-[11px] text-[#f8fafc]"
                />
                <input
                  value={peerPin}
                  onChange={(e) => setPeerPin(e.target.value)}
                  placeholder={lang === 'en' ? 'Peer 6-digit PIN' : 'Eş 6 Haneli PIN'}
                  className="sm:col-span-3 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-mono text-[11px] text-[#f8fafc]"
                />
                <select
                  value={syncDir}
                  onChange={(e) => setSyncDir(e.target.value as 'bidirectional' | 'pull' | 'push')}
                  className="sm:col-span-2 rounded border border-[#334155] bg-[#111827] px-2 py-1.5 text-[11px] text-[#f8fafc]"
                >
                  <option value="bidirectional">{lang === 'en' ? '2-Way' : 'Çift Yönlü'}</option>
                  <option value="pull">{lang === 'en' ? 'Pull Only' : 'Yalnız Çek'}</option>
                  <option value="push">{lang === 'en' ? 'Push Only' : 'Yalnız Gönder'}</option>
                </select>
                <button
                  onClick={runPeerSync}
                  disabled={syncBusy || !peerUrl.trim() || !peerPin.trim()}
                  className="sm:col-span-2 rounded bg-[#38bdf8] px-2.5 py-1.5 font-bold text-[#0b1120] hover:bg-[#7dd3fc] disabled:opacity-50"
                >
                  {syncBusy ? (lang === 'en' ? 'Syncing...' : 'Eşitleniyor...') : (lang === 'en' ? 'Sync' : 'Eşitle')}
                </button>
              </div>
              {syncMsg && (
                <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2.5 py-1.5 text-[11px] text-[#6ee7b7]">
                  {syncMsg}
                </div>
              )}
            </div>

            <button
              onClick={onSafeEject}
              className="w-full rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
            >
              <Power className="inline h-4 w-4 mr-1" />{t.usbEject}
            </button>
          </div>

          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2.5 text-xs">
            <div className="flex items-center justify-between">
              <span className="font-bold text-sm text-[#f8fafc]"><Trash2 className="inline h-4 w-4 mr-1 text-[#f59e0b]" />{t.settings.cleanupTitle}</span>
              <span className="font-mono text-[#7bd0ff]">
                {(candidates.reduce((a, b) => a + b.size_bytes, 0) / 1073741824).toFixed(2)} GB
              </span>
            </div>
            {cleanMsg && <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 p-2 text-[#56e5a9]">{cleanMsg}</div>}
            <div className="space-y-1.5">
              {candidates.map((c) => (
                <label key={c.id} className="flex items-start gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={checked.has(c.id)}
                    onChange={() => {
                      const n = new Set(checked);
                      if (n.has(c.id)) n.delete(c.id); else n.add(c.id);
                      setChecked(n);
                    }}
                    className="mt-0.5 accent-[#f59e0b]"
                  />
                  <div className="flex-1">
                    <div className="flex justify-between font-semibold text-[#f8fafc]">
                      <span>{c.label}</span>
                      <span className="font-mono text-[#ffc174]">{(c.size_bytes / 1048576).toFixed(0)} MB</span>
                    </div>
                    <div className="text-[11px] text-[#94a3b8]">{c.reason}</div>
                  </div>
                </label>
              ))}
              {candidates.length === 0 && <div className="text-[#94a3b8]">{t.settings.cleanupEmpty}</div>}
            </div>
            {checked.size > 0 && (
              <button onClick={runClean} className="w-full rounded border border-[#ffb4ab]/40 bg-[#93000a]/60 py-2 font-bold text-[#ffdad6]">
                {t.settings.cleanupBtn}
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Android APKs Section */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
            <Smartphone className="h-4 w-4 text-[#38bdf8]" />
            <span>{t.settings.apkTitle}</span>
          </div>
          <span className="font-mono text-xs text-[#56e5a9]">{snap.apks.length} {t.settings.apkReady}</span>
        </div>
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          {snap.apks.map((apk) => {
            const base = snap.lan_enabled ? `http://${snap.lan_ip}:${snap.http_port}` : `http://127.0.0.1:${snap.http_port}`;
            return (
              <div key={apk} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 flex items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="truncate text-xs font-bold text-[#f8fafc]">{apk}</div>
                  <a href={`/apk/${encodeURIComponent(apk)}`} download={apk} className="mt-1 inline-block text-[11px] font-semibold text-[#f59e0b] hover:underline">
                    <Download className="inline h-3 w-3 mr-0.5" />APK
                  </a>
                </div>
                <QrCanvas value={`${base}/apk/${encodeURIComponent(apk)}`} size={52} />
              </div>
            );
          })}
          {snap.apks.length === 0 && (
            <button onClick={() => onNavigate('setup')} className="rounded border border-[#38bdf8]/40 bg-[#0b1120] p-3 text-left text-xs text-[#7bd0ff]">
              {lang === 'en' ? 'Download APKs from Setup & Download Center →' : 'APK Paketlerini Kurulum & İndirme Merkezinden İndir →'}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
