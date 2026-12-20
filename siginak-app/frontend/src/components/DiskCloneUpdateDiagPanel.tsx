import { useEffect, useRef, useState } from 'react';
import {
  Activity, CheckCircle2, Copy, Cpu, Download, FileSignature, HardDrive,
  Printer, RefreshCw, ShieldAlert, ShieldCheck, Thermometer, Trash2, Upload, Wrench
} from 'lucide-react';
import { QrCanvas } from './QrCanvas';
import type { DiagnosticsReport, DriveInfo, SystemSnapshot, UsbClonePlan, UsbCloneProgress } from '../types';

function fmtGiB(bytes: number) {
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GiB`;
  if (mb >= 1) return `${mb.toFixed(1)} MiB`;
  return `${Math.round(bytes / 1024)} KiB`;
}

export function DiskCloneUpdateDiagPanel({
  snap,
  isEn,
  onRefresh,
  initialSub = 'diag',
  lockSub = false,
}: {
  snap: SystemSnapshot;
  isEn: boolean;
  onRefresh: () => void;
  initialSub?: 'diag' | 'clone' | 'bundle';
  lockSub?: boolean;
}) {
  const [sub, setSub] = useState<'diag' | 'clone' | 'bundle'>(initialSub);
  useEffect(() => {
    if (initialSub) setSub(initialSub);
  }, [initialSub]);

  // Feature #8 Diagnostics State
  const [diag, setDiag] = useState<DiagnosticsReport | null>(null);
  const [diagBusy, setDiagBusy] = useState(false);
  const [deepHash, setDeepHash] = useState(false);
  const [diagMsg, setDiagMsg] = useState('');

  // Feature #3a Clone State
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [cloneSrc, setCloneSrc] = useState(snap.usb_root || '');
  const [cloneDst, setCloneDst] = useState('');
  const [clonePlan, setClonePlan] = useState<UsbClonePlan | null>(null);
  const [cloneProg, setCloneProg] = useState<UsbCloneProgress | null>(null);
  const [cloneBusy, setCloneBusy] = useState(false);
  const [cloneMsg, setCloneMsg] = useState('');

  // Feature #3b Signed Bundle State
  const [bundlePaths, setBundlePaths] = useState('SIGINAK_DURUM/saha_raporlari.json\nSIGINAK_DURUM/harita_saha_gunlugu.json');
  const [bundleNotes, setBundleNotes] = useState('');
  const [bundleMsg, setBundleMsg] = useState('');
  const [inspectRes, setInspectRes] = useState<any>(null);
  const [pendingBundleFile, setPendingBundleFile] = useState<File | null>(null);
  const bundleInpRef = useRef<HTMLInputElement>(null);

  const loadDrives = async () => {
    try {
      const r = await fetch('/api/usb/drives');
      if (r.ok) {
        const j = await r.json();
        setDrives(j.drives || []);
      }
    } catch {}
  };

  const runDiagnostics = async (deep = deepHash) => {
    setDiagBusy(true);
    setDiagMsg('');
    try {
      const r = await fetch(`/api/system/diagnostics-report?deep=${deep ? '1' : '0'}`);
      if (r.ok) {
        setDiag(await r.json());
      } else {
        setDiagMsg(isEn ? 'Failed to run diagnostics.' : 'Teşhis taraması başarısız.');
      }
    } catch (e: any) {
      setDiagMsg(String(e?.message || e));
    } finally {
      setDiagBusy(false);
    }
  };

  useEffect(() => {
    loadDrives();
    setCloneSrc(snap.usb_root || '');
  }, [snap.usb_root]);

  useEffect(() => {
    if (!cloneProg?.active) return;
    const id = setInterval(async () => {
      try {
        const r = await fetch('/api/usb/clone/status');
        if (r.ok) {
          const j = await r.json();
          if (j?.progress) {
            setCloneProg(j.progress);
            if (!j.progress.active) {
              loadDrives();
              onRefresh();
            }
          }
        }
      } catch {}
    }, 800);
    return () => clearInterval(id);
  }, [cloneProg?.active]);

  const cleanOrphans = async () => {
    const r = await fetch('/api/cleanup/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ids: ['orphan_parts'] }),
    });
    const j = await r.json();
    if (j?.ok) {
      setDiagMsg(
        isEn
          ? `Cleaned ${fmtGiB(j.freed_bytes || 0)} of orphaned partial downloads.`
          : `${fmtGiB(j.freed_bytes || 0)} yarıda kalmış geçici indirme kalıntısı temizlendi.`
      );
      runDiagnostics();
      onRefresh();
    }
  };

  const syncCrossPlatformLaunchers = async () => {
    setDiagMsg('');
    try {
      const r = await fetch('/api/usb/sync-launchers', { method: 'POST' });
      const j = await r.json();
      if (r.ok && j?.ok) {
        const rep = j.report || {};
        const upd = (rep.updated || []).join(', ') || (isEn ? 'Already up to date' : 'Zaten güncel');
        setDiagMsg(
          isEn
            ? `Cross-platform launchers synced (${upd}). Linux: ${rep.has_linux_launcher ? 'OK' : 'Missing'}, Windows: ${rep.has_windows_launcher ? 'OK' : 'Missing'}`
            : `Çapraz platform başlatıcıları güncellendi (${upd}). Linux: ${rep.has_linux_launcher ? 'Hazır ✓' : 'Eksik'}, Windows: ${rep.has_windows_launcher ? 'Hazır ✓' : 'Eksik'}`
        );
        runDiagnostics();
        onRefresh();
      } else {
        setDiagMsg(j?.error || (isEn ? 'Launcher sync failed' : 'Başlatıcı eşitleme başarısız'));
      }
    } catch {
      setDiagMsg(isEn ? 'Launcher sync error' : 'Başlatıcı eşitleme hatası');
    }
  };

  const repairMissingFromDiag = async () => {
    if (!diag?.missing_repair_ids?.length) return;
    const r = await fetch('/api/downloads/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ids: diag.missing_repair_ids, force_target: true }),
    });
    const j = await r.json();
    setDiagMsg(
      isEn
        ? `Queued ${(j.started || []).length} missing items for download.`
        : `${(j.started || []).length} eksik temel paket indirme kuyruğuna eklendi.`
    );
  };

  const runClonePlan = async () => {
    if (!cloneSrc.trim() || !cloneDst.trim()) return;
    setCloneBusy(true);
    setCloneMsg('');
    setClonePlan(null);
    try {
      const r = await fetch('/api/usb/clone/plan', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source_root: cloneSrc.trim(), target_root: cloneDst.trim() }),
      });
      const j = await r.json();
      if (r.ok && j.ok) setClonePlan(j);
      else setCloneMsg(j.error || 'Clone plan failed');
    } finally {
      setCloneBusy(false);
    }
  };

  const startClone = async () => {
    if (!clonePlan) return;
    setCloneBusy(true);
    setCloneMsg('');
    try {
      const r = await fetch('/api/usb/clone/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source_root: cloneSrc.trim(), target_root: cloneDst.trim() }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        const sr = await fetch('/api/usb/clone/status');
        const sj = await sr.json();
        if (sj?.progress) setCloneProg(sj.progress);
      } else {
        setCloneMsg(j.error || 'Clone start error');
      }
    } finally {
      setCloneBusy(false);
    }
  };

  const cancelClone = async () => {
    await fetch('/api/usb/clone/cancel', { method: 'POST' });
  };

  const createBundle = async () => {
    setBundleMsg('');
    const list = bundlePaths.split('\n').map((s) => s.trim()).filter(Boolean);
    if (!list.length) return;
    const r = await fetch('/api/update-bundle/create', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ rel_paths: list, notes: bundleNotes }),
    });
    if (!r.ok) {
      const j = await r.json().catch(() => null);
      setBundleMsg(j?.error || 'Paket oluşturulamadı');
      return;
    }
    const fp = r.headers.get('x-siginak-signer-fingerprint') || '';
    const blob = await r.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `siginak_${new Date().toISOString().slice(0, 10)}.siginak-update`;
    a.click();
    URL.revokeObjectURL(url);
    setBundleMsg(
      isEn
        ? `Signed bundle downloaded! Ed25519 Fingerprint: ${fp}`
        : `İmzalı .siginak-update paketi oluşturuldu! Ed25519 Parmak İzi: ${fp}`
    );
  };

  const inspectOrApplyBundle = async (apply: boolean) => {
    if (!pendingBundleFile) return;
    setBundleMsg('');
    const buf = await pendingBundleFile.arrayBuffer();
    const r = await fetch(apply ? '/api/update-bundle/apply' : '/api/update-bundle/inspect', {
      method: 'POST',
      headers: { 'Content-Type': 'application/octet-stream' },
      body: buf,
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j?.ok) {
      setInspectRes(j);
      if (apply) {
        setBundleMsg(
          isEn
            ? `Verified & applied ${(j.applied_files || []).length} files onto disk!`
            : `Ed25519 imza & SHA-256 doğrulandı; ${(j.applied_files || []).length} dosya diske uygulandı!`
        );
        onRefresh();
      }
    } else {
      setInspectRes(null);
      setBundleMsg(j?.error || 'İmza/bütünlük doğrulaması başarısız!');
    }
  };

  return (
    <div className="tactical-panel rounded-xl p-4 space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-3 no-print">
        <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
          <HardDrive className="h-4 w-4 text-[#f59e0b]" />
          <span>
            {lockSub && sub === 'diag'
              ? (isEn ? 'Local Library Diagnostics & Health Report (PDF)' : 'Yerel Kütüphane Teşhis & Bütünlük Raporu (PDF)')
              : lockSub
                ? (isEn ? 'USB-to-USB Delta Clone & Signed Update Bundles' : 'USB-USB Delta Klonlama & İmzalı Güncelleme Paketi')
                : (isEn ? 'Disk Clone, Signed Offline Updates & Diagnostics PDF' : 'Disk Teşhisi (PDF), USB Klonlama & İmzalı Çevrimdışı Güncelleme')}
          </span>
        </div>
        {(!lockSub || sub !== 'diag') && (
          <div className="flex flex-wrap gap-1.5 text-xs">
            {!lockSub && (
              <button
                type="button"
                onClick={() => setSub('diag')}
                className={`rounded-md border px-2.5 py-1 font-semibold ${sub === 'diag' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
              >
                <Activity className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Plug & Check Report (PDF)' : 'Diski Tak & Kontrol Et (PDF)'}
              </button>
            )}
            <button
              type="button"
              onClick={() => setSub('clone')}
              className={`rounded-md border px-2.5 py-1 font-semibold ${sub === 'clone' ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              <Copy className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'USB-to-USB Delta Clone' : 'USB-USB Delta Klonlama'}
            </button>
            <button
              type="button"
              onClick={() => setSub('bundle')}
              className={`rounded-md border px-2.5 py-1 font-semibold ${sub === 'bundle' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              <FileSignature className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Signed .siginak-update' : 'İmzalı Güncelleme Paketi'}
            </button>
          </div>
        )}
      </div>

      {/* FEATURE #8: DIAGNOSTICS REPORT PDF */}
      {sub === 'diag' && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2 no-print">
            <div className="flex items-center gap-3 text-xs">
              <button
                type="button"
                disabled={diagBusy}
                onClick={() => runDiagnostics()}
                className="rounded-lg bg-[#f59e0b] px-3.5 py-1.5 font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
              >
                <RefreshCw className={`inline h-3.5 w-3.5 mr-1 ${diagBusy ? 'animate-spin' : ''}`} />
                {diagBusy ? (isEn ? 'Checking Disk & Hashes...' : 'Disk & Bütünlük Taranıyor...') : (isEn ? 'Run Disk Diagnostic' : 'Diski Tara ve Rapor Üret')}
              </button>
              <label className="flex items-center gap-1.5 text-[#cbd5e1] cursor-pointer">
                <input type="checkbox" checked={deepHash} onChange={(e) => setDeepHash(e.target.checked)} className="accent-[#f59e0b]" />
                {isEn ? 'Full Multi-GB SHA-256 Audit (slower)' : 'Dev Dosyalarda Tam SHA-256 Hesapla'}
              </label>
            </div>
            {diag && (
              <div className="flex flex-wrap gap-2 text-xs">
                {diag.orphan_count > 0 && (
                  <button type="button" onClick={cleanOrphans} className="rounded border border-[#ef4444]/50 bg-[#7f1d1d]/30 px-2.5 py-1 font-bold text-[#fecaca]">
                    <Trash2 className="inline h-3 w-3 mr-1" />{isEn ? `Clean ${diag.orphan_count} Orphans` : `${diag.orphan_count} Yetim .part Temizle`}
                  </button>
                )}
                {diag.missing_repair_ids.length > 0 && (
                  <button type="button" onClick={repairMissingFromDiag} className="rounded border border-[#38bdf8]/50 bg-[#0284c7]/25 px-2.5 py-1 font-bold text-[#7bd0ff]">
                    <Wrench className="inline h-3 w-3 mr-1" />{isEn ? `Download Missing (${diag.missing_repair_ids.length})` : `Eksikleri İndir (${diag.missing_repair_ids.length})`}
                  </button>
                )}
                <button type="button" onClick={syncCrossPlatformLaunchers} className="rounded border border-[#a855f7]/50 bg-[#a855f7]/15 px-2.5 py-1 font-bold text-[#e9d5ff] hover:bg-[#a855f7] hover:text-[#0b1120]">
                  <ShieldCheck className="inline h-3 w-3 mr-1" />{isEn ? 'Sync Linux + Win Launchers' : 'Linux + Win Başlatıcı Eşitle'}
                </button>
                <button type="button" onClick={() => window.print()} className="rounded bg-[#10b981] px-3 py-1 font-bold text-[#0b1120]">
                  <Printer className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Export PDF / Print' : 'PDF Kaydet / Yazdır'}
                </button>
              </div>
            )}
          </div>

          {diagMsg && <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-3 py-1.5 text-xs text-[#56e5a9]">{diagMsg}</div>}

          {diag && (
            <div className="print-doc-page rounded-lg border border-[#334155] bg-[#0b1120] p-4 space-y-3 text-xs">
              <div className="flex flex-wrap items-start justify-between gap-3 border-b border-[#1e293b] pb-3">
                <div>
                  <div className="text-[11px] font-mono uppercase text-[#94a3b8]">SIĞINAK PORTAL — YEREL KÜTÜPHANE TEŞHİS RAPORU</div>
                  <div className="text-base font-bold text-[#f8fafc] mt-0.5">{diag.usb_root}</div>
                  <div className="font-mono text-[10px] text-[#7bd0ff] mt-0.5">
                    Rapor Mührü SHA-256: {diag.report_sha256.slice(0, 24)}...
                  </div>
                </div>
                <div className="flex items-center gap-3">
                  <div className={`rounded-lg border px-3 py-2 text-center font-mono ${diag.health_score >= 85 ? 'border-[#10b981] text-[#56e5a9]' : diag.health_score >= 60 ? 'border-[#f59e0b] text-[#ffc174]' : 'border-[#ef4444] text-[#fca5a5]'}`}>
                    <div className="text-xl font-black">{diag.health_score}/100</div>
                    <div className="text-[10px]">{isEn ? 'HEALTH SCORE' : 'SAĞLIK SKORU'}</div>
                  </div>
                  <QrCanvas value={`SIGINAK-DIAG|${diag.health_score}|${diag.passed_count}/${diag.total_checked}|${diag.report_sha256.slice(0, 16)}`} size={72} />
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2 md:grid-cols-4 font-mono">
                <div className="rounded border border-[#1e293b] bg-[#080d1a] p-2">
                  <div className="text-[10px] text-[#94a3b8]">{isEn ? 'DISK R/W & SPACE' : 'DİSK & ALAN'}</div>
                  <div className="font-bold text-[#56e5a9]">{diag.disk_writable ? 'R/W OK ✓' : 'SALT OKUNUR!'} • {diag.disk_free_gb}/{diag.disk_total_gb} GiB</div>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#080d1a] p-2">
                  <div className="text-[10px] text-[#94a3b8]">{isEn ? 'POWER / BATTERY' : 'GÜÇ / PİL'}</div>
                  <div className="font-bold text-[#ffc174]">
                    {diag.power?.has_battery ? `${diag.power.battery_pct ?? '?'}% ${diag.power.on_ac ? '(AC)' : '(Bat)'}` : 'AC / Masaüstü'}
                  </div>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#080d1a] p-2">
                  <div className="text-[10px] text-[#94a3b8]"><Thermometer className="inline h-3 w-3 mr-0.5" />{isEn ? 'THERMAL' : 'SICAKLIK'}</div>
                  <div className="font-bold text-[#7bd0ff]">
                    {diag.thermal_sensors.length ? diag.thermal_sensors.slice(0, 2).map((t) => `${t.zone}:${t.temp_c}°C`).join(' • ') : 'Sensör normal / N/A'}
                  </div>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#080d1a] p-2">
                  <div className="text-[10px] text-[#94a3b8]"><Cpu className="inline h-3 w-3 mr-0.5" />RAM / ORPHANS</div>
                  <div className="font-bold text-[#cbd5e1]">{diag.free_ram_gb}/{diag.total_ram_gb} GiB • {diag.orphan_count} .part</div>
                </div>
              </div>

              {(diag.usb_fs || (diag.cross_platform_notes && diag.cross_platform_notes.length > 0)) && (
                <div className={`rounded border p-2.5 text-[11px] space-y-1 ${
                  diag.win_compat === 'linux_only'
                    ? 'border-[#ef4444]/60 bg-[#7f1d1d]/30 text-[#fecaca]'
                    : diag.win_compat === 'fat32_4gb_limit'
                      ? 'border-[#f59e0b]/60 bg-[#f59e0b]/15 text-[#fde68a]'
                      : 'border-[#10b981]/40 bg-[#10b981]/10 text-[#d1fae5]'
                }`}>
                  <div className="flex flex-wrap items-center justify-between gap-2 font-mono font-bold">
                    <span>
                      {isEn ? 'Cross-Platform USB:' : 'Çapraz Platform USB (Linux ↔ Windows):'} {diag.usb_fs || 'Bilinmiyor'} •{' '}
                      {diag.win_compat === 'full' ? (isEn ? 'Full Compatible (exFAT)' : 'Tam Uyumlu (exFAT)')
                        : diag.win_compat === 'linux_only' ? (isEn ? 'INVISIBLE ON WINDOWS (ext4/btrfs)' : 'WINDOWS GÖRMEZ (ext4/btrfs)')
                          : diag.win_compat === 'fat32_4gb_limit' ? (isEn ? '4GB File Limit (FAT32)' : '4 GB Dosya Limiti (FAT32)')
                            : diag.win_compat === 'ntfs' ? (isEn ? 'NTFS (unmount safely!)' : 'NTFS (güvenle çıkarın!)')
                              : (isEn ? 'Local / Folder' : 'Yerel Klasör')}
                    </span>
                    <span>
                      Linux: {diag.has_linux_launcher ? '✓' : '✗'} • Win.exe: {diag.has_windows_launcher ? '✓' : '✗'}
                    </span>
                  </div>
                  {(diag.cross_platform_notes || []).map((n, i) => (
                    <div key={i} className="leading-snug opacity-95">• {n}</div>
                  ))}
                </div>
              )}

              <div className="max-h-72 overflow-y-auto rounded border border-[#1e293b]">
                <table className="w-full text-left font-mono text-[11px]">
                  <thead className="bg-[#080d1a] text-[#94a3b8]">
                    <tr>
                      <th className="p-2">{isEn ? 'Module / Archive' : 'Paket / Arşiv'}</th>
                      <th className="p-2">{isEn ? 'Status' : 'Durum'}</th>
                      <th className="p-2">{isEn ? 'Size' : 'Boyut'}</th>
                      <th className="p-2">SHA-256 / Detail</th>
                    </tr>
                  </thead>
                  <tbody>
                    {diag.checks.map((c) => (
                      <tr key={c.id} className="border-t border-[#1e293b]">
                        <td className="p-2 text-[#e2e8f0]">{c.label}</td>
                        <td className="p-2">
                          <span className={`font-bold ${c.status === 'ok' ? 'text-[#56e5a9]' : c.status === 'missing' ? 'text-[#fbbf24]' : 'text-[#fca5a5]'}`}>
                            {c.status.toUpperCase()}
                          </span>
                        </td>
                        <td className="p-2 text-[#cbd5e1]">{c.size_bytes > 0 ? fmtGiB(c.size_bytes) : '—'}</td>
                        <td className="p-2 text-[#94a3b8] truncate max-w-[260px]" title={c.sha256 || c.detail}>
                          {c.sha256 ? `${c.sha256.slice(0, 16)}...` : c.detail}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      )}

      {/* FEATURE #3a: USB-TO-USB DELTA CLONE */}
      {sub === 'clone' && (
        <div className="space-y-3 text-xs">
          <p className="text-[#94a3b8]">
            {isEn ? 'Synchronize an entire archive onto a backup USB drive copying ONLY missing or changed files with atomic verification and 10% safety headroom.' : 'Ana diskinizdeki arşivi ikinci bir yedek USB belleğe tek tıkla eşitleyin — yalnızca eksik veya değişmiş dosyaları atomik olarak kopyalar.'}
          </p>
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
            <div>
              <label className="text-[11px] font-bold text-[#94a3b8]">{isEn ? 'Source Archive Disk' : 'Kaynak Disk / Klasör'}</label>
              <input list="cloneDriveList" value={cloneSrc} onChange={(e) => setCloneSrc(e.target.value)} className="mt-1 w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#7bd0ff]" />
            </div>
            <div>
              <label className="text-[11px] font-bold text-[#94a3b8]">{isEn ? 'Target Backup USB Disk' : 'Hedef Yedek USB Disk'}</label>
              <input list="cloneDriveList" value={cloneDst} onChange={(e) => setCloneDst(e.target.value)} placeholder="/run/media/... veya D:\\" className="mt-1 w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#56e5a9]" />
            </div>
            <datalist id="cloneDriveList">
              {drives.map((d) => <option key={d.path} value={d.path}>{`${d.label} (${d.free_gb.toFixed(1)} GiB boş)`}</option>)}
            </datalist>
          </div>
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={cloneBusy} onClick={runClonePlan} className="rounded-lg border border-[#38bdf8] bg-[#0284c7]/20 px-3.5 py-1.5 font-bold text-[#7bd0ff]">
              {isEn ? '1. Analyze Delta Diff' : '1. Farkları Analiz Et (Delta)'}
            </button>
            {clonePlan && clonePlan.missing_count + clonePlan.updated_count > 0 && clonePlan.sufficient_space && !cloneProg?.active && (
              <button type="button" disabled={cloneBusy} onClick={startClone} className="rounded-lg bg-[#f59e0b] px-4 py-1.5 font-bold text-[#0b1120]">
                {isEn ? `2. Start Delta Clone (${fmtGiB(clonePlan.total_copy_bytes)})` : `2. Tek Tıkla Eşitle (${fmtGiB(clonePlan.total_copy_bytes)})`}
              </button>
            )}
            {cloneProg?.active && (
              <button type="button" onClick={cancelClone} className="rounded-lg border border-[#ef4444] bg-[#7f1d1d] px-3 py-1.5 font-bold text-[#fecaca]">
                {isEn ? 'Stop Clone' : 'Klonlamayı Durdur'}
              </button>
            )}
          </div>
          {cloneMsg && <div className="rounded border border-[#ef4444]/40 bg-[#7f1d1d]/20 px-3 py-1.5 text-[#fca5a5]">{cloneMsg}</div>}
          {clonePlan && (
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-1.5 font-mono">
              <div>
                {isEn ? 'Missing' : 'Eksik'}: <b className="text-[#fbbf24]">{clonePlan.missing_count}</b> •{' '}
                {isEn ? 'Changed' : 'Güncellenecek'}: <b className="text-[#7bd0ff]">{clonePlan.updated_count}</b> •{' '}
                {isEn ? 'Identical (Skipped)' : 'Aynı (Atlanacak)'}: <b className="text-[#56e5a9]">{clonePlan.identical_count}</b>
              </div>
              <div>
                {isEn ? 'To Copy:' : 'Kopyalanacak:'} <b>{fmtGiB(clonePlan.total_copy_bytes)}</b> •{' '}
                {isEn ? 'Target Free:' : 'Hedef Boş:'} <b>{fmtGiB(clonePlan.target_free_bytes)}</b>{' '}
                {!clonePlan.sufficient_space && <span className="text-[#fca5a5] font-bold">({isEn ? 'Insufficient Space!' : 'Yetersiz Alan!'})</span>}
              </div>
            </div>
          )}
          {cloneProg && (cloneProg.active || cloneProg.done || cloneProg.error) && (
            <div className="rounded border border-[#38bdf8]/40 bg-[#0b1120] p-3 space-y-1.5">
              <div className="flex justify-between font-mono text-[11px]">
                <span className="truncate max-w-[65%] text-[#e2e8f0]">{cloneProg.done ? '✓ Eşitleme Tamamlandı' : cloneProg.current_file || '...'}</span>
                <span className="text-[#56e5a9]">{cloneProg.copied_files}/{cloneProg.total_files} • {cloneProg.speed_mbps} MB/s</span>
              </div>
              <div className="h-2 rounded-full bg-[#1e293b] overflow-hidden">
                <div
                  className="h-full bg-[#38bdf8]"
                  style={{ width: `${cloneProg.total_bytes ? Math.min(100, Math.round((cloneProg.copied_bytes / cloneProg.total_bytes) * 100)) : 100}%` }}
                />
              </div>
              {cloneProg.error && <div className="text-[#fca5a5]">{cloneProg.error}</div>}
            </div>
          )}
        </div>
      )}

      {/* FEATURE #3b: SIGNED .siginak-update BUNDLES */}
      {sub === 'bundle' && (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 text-xs">
          <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2">
            <div className="font-bold text-[#7bd0ff] flex items-center gap-1.5">
              <Download className="h-3.5 w-3.5" />{isEn ? 'Create Signed .siginak-update Package' : 'Ed25519 İmzalı .siginak-update Paketi Üret'}
            </div>
            <p className="text-[11px] text-[#94a3b8]">
              {isEn ? 'Enter USB-relative paths (PDFs, field logs, small docs) to pack & sign with Ed25519 + SHA-256.' : 'İnternet olmayan başka bir sığınağa USB ile taşımak istediğiniz göreli dosya yollarını yazın (satır başına 1 yol):'}
            </p>
            <textarea value={bundlePaths} onChange={(e) => setBundlePaths(e.target.value)} rows={4} className="w-full rounded border border-[#334155] bg-[#111827] p-2 font-mono text-[11px] text-[#f8fafc]" />
            <input value={bundleNotes} onChange={(e) => setBundleNotes(e.target.value)} placeholder={isEn ? 'Update release note...' : 'Güncelleme sürüm notu...'} className="w-full rounded border border-[#334155] bg-[#111827] px-2 py-1.5 text-[#f8fafc]" />
            <button type="button" onClick={createBundle} className="w-full rounded bg-[#10b981] py-1.5 font-bold text-[#0b1120]">
              {isEn ? 'Sign & Export .siginak-update' : 'Ed25519 İmzala ve İndir'}
            </button>
          </div>

          <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2">
            <div className="font-bold text-[#ffc174] flex items-center gap-1.5">
              <Upload className="h-3.5 w-3.5" />{isEn ? 'Verify & Install .siginak-update Package' : 'Gelen .siginak-update Paketini Doğrula ve Kur'}
            </div>
            <input
              ref={bundleInpRef}
              type="file"
              accept=".siginak-update,.tar.gz"
              onChange={(e) => setPendingBundleFile(e.target.files?.[0] || null)}
              className="w-full text-[11px] text-[#cbd5e1]"
            />
            <div className="flex gap-2">
              <button type="button" disabled={!pendingBundleFile} onClick={() => inspectOrApplyBundle(false)} className="flex-1 rounded border border-[#38bdf8] bg-[#0284c7]/20 py-1.5 font-bold text-[#7bd0ff] disabled:opacity-40">
                <ShieldCheck className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Verify Signature' : 'İmzayı Doğrula'}
              </button>
              <button type="button" disabled={!pendingBundleFile} onClick={() => inspectOrApplyBundle(true)} className="flex-1 rounded bg-[#f59e0b] py-1.5 font-bold text-[#0b1120] disabled:opacity-40">
                <CheckCircle2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Verify & Install' : 'Doğrula ve Kur'}
              </button>
            </div>
            {bundleMsg && (
              <div className="rounded border border-[#f59e0b]/40 bg-[#111827] px-2.5 py-1.5 text-[11px] text-[#ffc174]">
                <ShieldAlert className="inline h-3 w-3 mr-1" />{bundleMsg}
              </div>
            )}
            {inspectRes?.manifest && (
              <div className="rounded border border-[#10b981]/40 bg-[#052e16]/30 p-2 font-mono text-[10px] space-y-1 text-[#cbd5e1]">
                <div className="text-[#56e5a9] font-bold">Ed25519 SIGNATURE VALID ✓ | SHA-256 HASHES VALID ✓</div>
                <div>Fingerprint: {inspectRes.manifest.signer_fingerprint}</div>
                <div>Files ({inspectRes.manifest.files.length}): {inspectRes.manifest.files.map((f: any) => f.rel_path).join(', ')}</div>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

