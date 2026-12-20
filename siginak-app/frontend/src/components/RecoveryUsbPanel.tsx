import { useEffect, useState } from 'react';
import { AlertTriangle, CheckCircle2, FileCheck2, HardDrive, ShieldCheck, Usb, Wrench } from 'lucide-react';

interface DualPlan {
  disk_gb: number;
  efi_boot_mb: number;
  safety_free_mb: number;
  iso_reserve_mb: number;
  siginak_data_mb: number;
  fs_type: string;
  linux_cmd: string;
  windows_steps: string[];
}

interface IsoFile {
  name: string;
  rel_path: string;
  size_bytes: number;
}

interface RecoveryPreset {
  id: string;
  name: string;
  arch: string;
  approx_mb: number;
  purpose_tr: string;
  purpose_en: string;
}

export function RecoveryUsbPanel({ isEn }: { isEn: boolean }) {
  const [diskGb, setDiskGb] = useState(128);
  const [isoReserveGb, setIsoReserveGb] = useState(4);
  const [plan, setPlan] = useState<DualPlan | null>(null);
  const [planErr, setPlanErr] = useState('');
  const [isos, setIsos] = useState<IsoFile[]>([]);
  const [presets, setPresets] = useState<RecoveryPreset[]>([]);
  const [ventoyReady, setVentoyReady] = useState(false);
  const [expectedSha, setExpectedSha] = useState('');
  const [verifyMsg, setVerifyMsg] = useState('');
  const [verifying, setVerifying] = useState('');
  const [ventoyMsg, setVentoyMsg] = useState('');

  const loadStatus = async () => {
    try {
      const r = await fetch('/api/recovery/status');
      const j = await r.json();
      if (j?.ok && j.recovery) {
        setIsos(j.recovery.isos || []);
        setPresets(j.recovery.presets || []);
        setVentoyReady(Boolean(j.recovery.ventoy_json_present));
      }
    } catch {}
  };

  useEffect(() => { loadStatus(); }, []);

  useEffect(() => {
    setPlanErr('');
    fetch(`/api/recovery/plan?disk_gb=${diskGb}&iso_reserve_gb=${isoReserveGb}`)
      .then((r) => r.json())
      .then((j) => {
        if (j?.ok && j.plan) setPlan(j.plan);
        else { setPlan(null); setPlanErr(j?.error || 'Invalid plan'); }
      })
      .catch(() => {});
  }, [diskGb, isoReserveGb]);

  const verifyIso = async (rel_path: string) => {
    setVerifying(rel_path);
    setVerifyMsg('');
    try {
      const r = await fetch('/api/recovery/verify-iso', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rel_path, expected_sha256: expectedSha.trim() || null }),
      });
      const j = await r.json();
      if (r.ok) {
        const verdict = j.matched === true ? '✅ SHA-256 MATCHED' : j.matched === false ? '⛔ HASH MISMATCH' : 'ℹ HASH COMPUTED';
        setVerifyMsg(`${rel_path}: ${verdict} — SHA-256: ${j.sha256}`);
      } else {
        setVerifyMsg(`⚠ ${j?.error || 'Verify error'}`);
      }
    } finally {
      setVerifying('');
    }
  };

  const writeVentoyJson = async () => {
    const r = await fetch('/api/recovery/write-ventoy-json', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({}),
    });
    const j = await r.json();
    if (j?.ok) {
      setVentoyMsg(isEn ? `Generated ${j.rel_path} on USB ✓` : `Diskte ${j.rel_path} oluşturuldu ✓`);
      loadStatus();
    } else {
      setVentoyMsg(`⚠ ${j?.error || 'Error'}`);
    }
  };

  return (
    <div className="space-y-4">
      <div className="rounded-lg border border-[#f59e0b]/40 bg-[#f59e0b]/10 p-3 text-xs text-[#fde68a] flex items-start gap-2.5">
        <AlertTriangle className="h-4 w-4 text-[#f59e0b] shrink-0 mt-0.5" />
        <div>
          <span className="font-bold text-white">{isEn ? 'OPTIONAL DUAL-BOOT RESCUE USB (Ventoy + SystemRescue): ' : 'OPSİYONEL ÇİFT AMAÇLI KURTARMA USB (Ventoy + SystemRescue): '}</span>
          {isEn
            ? 'This assistant plans dual partitions and verifies offline rescue ISOs by SHA-256 without touching any live disk. Always verify your target block device before formatting a fresh rescue drive.'
            : 'Bu yardımcı, verilerinizi korumak için disk biçimlendirme komutunu kendisi çalıştırmaz; çift bölümlü düzeni (>=%10 boş pay ile) hesaplar, kurtarma ISO dosyalarını SHA-256 ile doğrular ve ventoy.json yapılandırmasını üretir.'}
        </div>
      </div>

      {/* Dual-Partition Planner */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
          <HardDrive className="h-4 w-4 text-[#38bdf8]" />
          <span>{isEn ? 'Dual-Partition Rescue USB Planner (exFAT Data + VTOYEFI)' : 'Çift-Bölümlü Kurtarma USB Planlayıcısı (exFAT Veri + 32MB VTOYEFI)'}</span>
        </div>

        <div className="grid gap-3 sm:grid-cols-2 text-xs">
          <label className="text-[#94a3b8]">
            {isEn ? 'USB Capacity (GB)' : 'Hedef USB Kapasitesi (GB)'}
            <select value={diskGb} onChange={(e) => setDiskGb(Number(e.target.value))} className="mt-1 w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]">
              {[32, 64, 128, 256, 512, 1024].map((g) => (
                <option key={g} value={g}>
                  {`${g} GB USB (~${Math.round(g * 0.898)} GB ${isEn ? 'usable' : 'gerçek'})`}
                </option>
              ))}
            </select>
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Rescue ISO Reserve (/ISOs/ GB)' : 'Kurtarma ISO Ayırma Payı (/ISOs/ GB)'}
            <input type="number" min={1} max={32} step={0.5} value={isoReserveGb} onChange={(e) => setIsoReserveGb(Number(e.target.value) || 4)} className="mt-1 w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]" />
          </label>
        </div>

        {planErr && <div className="text-xs text-[#fca5a5] font-mono">{planErr}</div>}
        {plan && (
          <div className="space-y-3 text-xs">
            <div className="grid gap-2 sm:grid-cols-4 font-mono">
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <div className="text-[10px] text-[#94a3b8]">VTOYEFI (Boot)</div>
                <div className="text-[#fcd34d] font-bold">{plan.efi_boot_mb} MB FAT16</div>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <div className="text-[10px] text-[#94a3b8]">{isEn ? 'SHELTER Data (exFAT)' : 'SIĞINAK Veri (exFAT)'}</div>
                <div className="text-[#7bd0ff] font-bold">{(plan.siginak_data_mb / 1024).toFixed(1)} GB</div>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <div className="text-[10px] text-[#94a3b8]">{isEn ? 'ISO Reserve (/ISOs/)' : 'ISO Alanı (/ISOs/)'}</div>
                <div className="text-[#a78bfa] font-bold">{(plan.iso_reserve_mb / 1024).toFixed(1)} GB</div>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <div className="text-[10px] text-[#94a3b8]">{isEn ? '10% Safety Reserve' : '%10 Güvenlik Payı'}</div>
                <div className="text-[#6ee7b7] font-bold">{(plan.safety_free_mb / 1024).toFixed(1)} GB</div>
              </div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#050811] p-2.5 font-mono text-[11px] text-[#cbd5e1] space-y-1">
              <div className="font-bold text-[#7bd0ff]">Linux (Ventoy2Disk.sh):</div>
              <div className="break-all select-all text-[#6ee7b7]">{plan.linux_cmd}</div>
              <div className="font-bold text-[#fcd34d] pt-1">Windows (Ventoy2Disk.exe):</div>
              {plan.windows_steps.map((s) => <div key={s}>{s}</div>)}
            </div>
          </div>
        )}
      </div>

      {/* On-disk ISO Scanner + SHA-256 Verifier + ventoy.json */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 text-xs">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
            <FileCheck2 className="h-4 w-4 text-[#10b981]" />
            <span>{isEn ? 'On-Disk Rescue ISOs & SHA-256 Integrity Check' : 'Diskteki Kurtarma ISO İmajları & SHA-256 Bütünlük Doğrulama'}</span>
          </div>
          <div className="flex items-center gap-2">
            <span className={`rounded px-2 py-0.5 text-[10px] font-bold ${ventoyReady ? 'bg-[#10b981]/20 text-[#6ee7b7]' : 'bg-[#334155] text-[#cbd5e1]'}`}>
              {ventoyReady ? 'ventoy.json ✓' : (isEn ? 'ventoy.json not written' : 'ventoy.json yok')}
            </span>
            <button onClick={writeVentoyJson} className="rounded bg-[#0284c7] px-3 py-1.5 font-bold text-white">
              <Wrench className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Write ventoy/ventoy.json' : 'ventoy.json Oluştur'}
            </button>
          </div>
        </div>
        {ventoyMsg && <div className="font-mono text-[#6ee7b7]">{ventoyMsg}</div>}

        <input
          value={expectedSha}
          onChange={(e) => setExpectedSha(e.target.value)}
          placeholder={isEn ? 'Optional expected SHA-256 checksum to compare against...' : 'Karşılaştırılacak beklenen SHA-256 özeti (opsiyonel)...'}
          className="w-full rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 font-mono text-[#f8fafc]"
        />

        {isos.length === 0 ? (
          <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-[#94a3b8]">
            <Usb className="inline h-4 w-4 mr-1 text-[#7bd0ff]" />
            {isEn
              ? 'No .iso images found yet under /ISOs/ or /06_TASINABILIR_YAZILIMLAR/Kurtarma_USB/.'
              : 'Henüz /ISOs/ veya 06_TASINABILIR_YAZILIMLAR/Kurtarma_USB/ altında .iso dosyası yok. SystemRescue veya GParted ISO dosyasını bu klasöre koyup doğrulayabilirsiniz.'}
          </div>
        ) : (
          <div className="space-y-1.5">
            {isos.map((iso) => (
              <div key={iso.rel_path} className="flex flex-wrap items-center justify-between gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <div>
                  <div className="font-semibold text-[#f8fafc]">{iso.name}</div>
                  <div className="font-mono text-[10px] text-[#64748b]">{iso.rel_path} · {(iso.size_bytes / 1048576).toFixed(1)} MB</div>
                </div>
                <button
                  onClick={() => verifyIso(iso.rel_path)}
                  disabled={verifying === iso.rel_path}
                  className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-1 font-bold text-[#6ee7b7] disabled:opacity-50"
                >
                  <ShieldCheck className="inline h-3.5 w-3.5 mr-1" />
                  {verifying === iso.rel_path ? '...' : (isEn ? 'Verify SHA-256' : 'SHA-256 Doğrula')}
                </button>
              </div>
            ))}
          </div>
        )}
        {verifyMsg && (
          <div className="rounded border border-[#334155] bg-[#050811] p-2 font-mono text-[11px] text-[#7bd0ff] break-all">
            <CheckCircle2 className="inline h-3.5 w-3.5 mr-1 text-[#10b981]" />{verifyMsg}
          </div>
        )}

        <div className="grid gap-2 sm:grid-cols-2 pt-1">
          {presets.map((p) => (
            <div key={p.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5">
              <div className="font-bold text-[#f8fafc]">{p.name} <span className="font-mono text-[10px] text-[#fcd34d]">~{p.approx_mb} MB ({p.arch})</span></div>
              <div className="text-[11px] text-[#94a3b8] mt-0.5">{isEn ? p.purpose_en : p.purpose_tr}</div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

