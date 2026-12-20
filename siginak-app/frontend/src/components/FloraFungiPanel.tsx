import { useEffect, useState } from 'react';
import {
  AlertTriangle, Camera, CheckSquare, Database, Eye, Flame, Leaf,
  Lock, Search, ShieldAlert, Skull, Square, Unlock
} from 'lucide-react';
import { OfflineTtsButton } from './OfflineTtsButton';
import { compressImageToDataUrl } from '../utils/imageUtils';

export interface LookalikeItem {
  id: number;
  scientific_name: string;
  common_name_tr: string;
  common_name_en: string;
  edibility: string;
  toxicity_level: number;
  key_diff_tr: string;
  key_diff_en: string;
  symptoms_toxin: string;
}

export interface FloraSpeciesRecord {
  id: number;
  kingdom: 'Plantae' | 'Fungi' | string;
  scientific_name: string;
  common_name_tr: string;
  common_name_en: string;
  family: string;
  genus: string;
  edibility: string;
  toxicity_level: number;
  requires_cooking: boolean;
  pregnancy_child_unsafe: boolean;
  spore_print: string;
  gill_type: string;
  ring_volva: string;
  latex_bruising: string;
  leaf_arrangement: string;
  odor: string;
  habitat: string;
  substrate: string;
  symptoms_toxin: string;
  lookalike_names: string[];
  key_diff_tr: string;
  key_diff_en: string;
  warnings_tr: string;
  warnings_en: string;
  source: string;
  image_ref: string;
  deadly_lookalikes: LookalikeItem[];
}

interface FloraStatusInfo {
  ok?: boolean;
  exists?: boolean;
  total_count?: number;
  fungi_count?: number;
  plant_count?: number;
  deadly_toxic_count?: number;
  lookalike_links?: number;
  images_available?: boolean;
  seed_only?: boolean;
}

interface FloraFungiPanelProps {
  isEn: boolean;
  onOpenPoisonProtocol: () => void;
}

const GILL_OPTIONS = [
  { val: '', tr: 'Tüm Şapka Altı', en: 'All Underside Types' },
  { val: 'free_gills', tr: 'Serbest Lamel (Bıçaklı)', en: 'Free Gills' },
  { val: 'false_forked_ridges', tr: 'Sahte Çatal Kıvrım', en: 'False Forked Ridges' },
  { val: 'pores', tr: 'Süngerimsi Gözenek', en: 'Spongy Pores' },
  { val: 'decurrent', tr: 'Sapa İnen Lamel', en: 'Decurrent Gills' },
  { val: 'honeycomb_pits', tr: 'Bal Peteği / İçi Boş', en: 'Honeycomb Pits' },
];

const RING_VOLVA_OPTIONS = [
  { val: '', tr: 'Halka / Çanak Tümü', en: 'All Stem Bases' },
  { val: 'ring+volva', tr: 'Çanak (Volva) + Yüzük (!)', en: 'Volva Cup + Ring (!)' },
  { val: 'cobweb_cortina', tr: 'Örümcek Ağı (Cortina) (!)', en: 'Cobweb Cortina (!)' },
  { val: 'ring_only', tr: 'Sadece Halka / Yüzük', en: 'Ring Only' },
  { val: 'none', tr: 'Halkasız & Çanaksız', en: 'No Ring / No Volva' },
];

const ODOR_OPTIONS = [
  { val: '', tr: 'Tüm Kokular', en: 'All Odors' },
  { val: 'foul_mousey_urine', tr: 'Fare İdrarı / Kötü (Baldıran!)', en: 'Mousey Urine (Hemlock!)' },
  { val: 'strong_garlic_pungent', tr: 'Keskin Sarımsak / Soğan', en: 'Strong Garlic' },
  { val: 'sweet_carrot', tr: 'Tatlı Havuç', en: 'Sweet Carrot' },
  { val: 'apricot_fruity', tr: 'Kayısı / Meyvemsi', en: 'Apricot / Fruity' },
  { val: 'radish', tr: 'Turp / Küf', en: 'Radish' },
];

function parseVlmField(text: string, label: string): string {
  const m = text.match(new RegExp(`(?:\\*?${label}\\*?\\s*[:=]\\s*)([^\\n|;]+)`, 'i'));
  return m ? m[1].trim() : '';
}

export function FloraFungiPanel({ isEn, onOpenPoisonProtocol }: FloraFungiPanelProps) {
  const [status, setStatus] = useState<FloraStatusInfo | null>(null);
  const [kingdom, setKingdom] = useState<'' | 'Fungi' | 'Plantae'>('');
  const [q, setQ] = useState('');
  const [gillType, setGillType] = useState('');
  const [ringVolva, setRingVolva] = useState('');
  const [odor, setOdor] = useState('');
  const [edibilityFilter, setEdibilityFilter] = useState('');

  const [results, setResults] = useState<FloraSpeciesRecord[]>([]);
  const [queryMs, setQueryMs] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const [photoUrl, setPhotoUrl] = useState<string | null>(null);
  const [vlmAvailable, setVlmAvailable] = useState(false);
  const [vlmBusy, setVlmBusy] = useState(false);
  const [vlmReport, setVlmReport] = useState('');
  const [vlmConfidencePct, setVlmConfidencePct] = useState<number | null>(null);

  // Stage 2 Lock State per Species ID
  const [ackConsumeLock, setAckConsumeLock] = useState<Record<number, boolean>>({});
  const [physChecklist, setPhysChecklist] = useState<Record<number, { trait: boolean; twin: boolean }>>({});
  const [hiddenThumbs, setHiddenThumbs] = useState<Record<number, boolean>>({});

  useEffect(() => {
    fetch('/api/med/flora-status')
      .then((r) => r.json())
      .then((j) => setStatus(j))
      .catch(() => {});
    fetch('/api/ai/vision-status')
      .then((r) => r.json())
      .then((j) => setVlmAvailable(Boolean(j?.vision_ready || j?.mmproj)))
      .catch(() => {});
  }, []);

  const runSearch = async (overrides?: {
    q?: string;
    kingdom?: string;
    gill?: string;
    ring?: string;
    odor?: string;
    edib?: string;
  }) => {
    const qV = overrides?.q ?? q;
    const kV = overrides?.kingdom ?? kingdom;
    const gV = overrides?.gill ?? gillType;
    const rV = overrides?.ring ?? ringVolva;
    const oV = overrides?.odor ?? odor;
    const eV = overrides?.edib ?? edibilityFilter;

    setBusy(true);
    try {
      const sp = new URLSearchParams();
      if (qV.trim()) sp.set('q', qV.trim());
      if (kV) sp.set('kingdom', kV);
      if (gV) sp.set('gill_type', gV);
      if (rV) sp.set('ring_volva', rV);
      if (oV) sp.set('odor', oV);
      if (eV) sp.set('edibility', eV);
      sp.set('limit', '15');

      const r = await fetch(`/api/med/flora-search?${sp.toString()}`);
      const j = await r.json();
      setResults(Array.isArray(j?.results) ? j.results : []);
      setQueryMs(typeof j?.query_ms === 'number' ? j.query_ms : null);
    } catch {
      setResults([]);
    }
    setBusy(false);
  };

  const handlePhotoUpload = async (file: File) => {
    try {
      const url = await compressImageToDataUrl(file, 1024);
      setPhotoUrl(url);
      setVlmReport('');
      setVlmConfidencePct(null);
    } catch {}
  };

  const inspectSpecimenWithVlm = async () => {
    if (!photoUrl || vlmBusy) return;
    setVlmBusy(true);
    setVlmReport('');
    try {
      const r = await fetch('/api/ai/chat-stream', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          query:
            'Inspect this plant or mushroom image strictly for botanical/mycological features ONLY (DO NOT certify edibility!). Output these lines:\n' +
            'KINGDOM: <Fungi or Plantae>\n' +
            'GILLS_OR_PORES: <free_gills / false_forked_ridges / pores / decurrent / honeycomb_pits / plant_leaf / unknown>\n' +
            'RING_VOLVA: <ring+volva / cobweb_cortina / ring_only / none / unknown>\n' +
            'KEY_TRAITS: <visible cap warts, purple stem blotches, milky latex, hollow stem, leaf arrangement>\n' +
            'CANDIDATE_GENUS: <most plausible Latin genus or candidate>\n' +
            'CONFIDENCE_PCT: <0-80 conservative integer confidence>',
          use_rag: false,
          images: [photoUrl],
          persona_system:
            'Strict botanical/mycological morphological observer. NEVER state a mushroom or wild plant is safe to eat. Always stay conservative and flag possible toxic lookalikes.',
        }),
      });
      if (!r.ok || !r.body) {
        setVlmReport(
          isEn
            ? 'Local VLM (--mmproj) offline; use the morphological checklist & Deadly Lookalike search below.'
            : 'Yerel VLM (--mmproj) kapalı; aşağıdaki morfolojik kontrol listesini ve Ölümcül İkiz aramasını kullanın.',
        );
        setVlmBusy(false);
        return;
      }
      const reader = r.body.getReader();
      const dec = new TextDecoder();
      let buf = '';
      let acc = '';
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        const lines = buf.split('\n');
        buf = lines.pop() || '';
        for (const ln of lines) {
          if (!ln.startsWith('data:')) continue;
          try {
            const ev = JSON.parse(ln.slice(5).trim());
            if (ev.type === 'token' && typeof ev.text === 'string') {
              acc += ev.text;
              setVlmReport(acc);
            }
          } catch {}
        }
      }

      const k = parseVlmField(acc, 'KINGDOM');
      const g = parseVlmField(acc, 'GILLS_OR_PORES');
      const rv = parseVlmField(acc, 'RING_VOLVA');
      const genus = parseVlmField(acc, 'CANDIDATE_GENUS');
      const confMatch = parseVlmField(acc, 'CONFIDENCE_PCT').match(/\d+/);
      const pct = confMatch ? Math.min(84, Math.max(5, Number(confMatch[0]))) : 65;
      setVlmConfidencePct(pct);

      const mappedK = /fungi/i.test(k) ? 'Fungi' : /plant/i.test(k) ? 'Plantae' : '';
      if (mappedK) setKingdom(mappedK as 'Fungi' | 'Plantae');
      const mappedG = GILL_OPTIONS.some((o) => o.val === g) ? g : '';
      if (mappedG) setGillType(mappedG);
      const mappedRv = RING_VOLVA_OPTIONS.some((o) => o.val === rv) ? rv : '';
      if (mappedRv) setRingVolva(mappedRv);
      if (genus && !/unknown/i.test(genus)) setQ(genus);

      await runSearch({
        q: genus && !/unknown/i.test(genus) ? genus : q,
        kingdom: mappedK || kingdom,
        gill: mappedG || gillType,
        ring: mappedRv || ringVolva,
      });
    } catch {
      setVlmReport(isEn ? 'VLM analysis failed.' : 'Görsel ön analiz başarısız.');
    }
    setVlmBusy(false);
  };

  const togglePhys = (id: number, key: 'trait' | 'twin') => {
    setPhysChecklist((p) => {
      const cur = p[id] || { trait: false, twin: false };
      return { ...p, [id]: { ...cur, [key]: !cur[key] } };
    });
  };

  const badgeForEdibility = (ed: string, lvl: number) => {
    if (lvl >= 3 || ed === 'deadly_toxic') {
      return { cls: 'bg-[#dc2626] text-white border-[#ef4444]', label: isEn ? 'DEADLY TOXIC' : 'ÖLÜMCÜL ZEHİRLİ' };
    }
    if (lvl === 2 || ed === 'toxic') {
      return { cls: 'bg-[#b91c1c]/40 text-[#fecaca] border-[#ef4444]', label: isEn ? 'TOXIC / HAZARDOUS' : 'ZEHİRLİ / TEHLİKELİ' };
    }
    if (ed === 'medicinal_external') {
      return { cls: 'bg-[#f59e0b]/20 text-[#ffc174] border-[#f59e0b]', label: isEn ? 'TOPICAL / CAUTION' : 'HARİCİ / ETKİLEŞİM RİSKLİ' };
    }
    return { cls: 'bg-[#eab308]/20 text-[#fde047] border-[#eab308]/70', label: isEn ? 'CONDITIONAL — LOOKALIKE LOCK' : 'KOŞULLU — ÖLÜMCÜL İKİZ KİLİDİ' };
  };

  return (
    <div className="space-y-4">
      {/* Non-removable Universal Toxicology Lock + Poisoning Emergency Link */}
      <div className="rounded-lg border-2 border-[#ef4444] bg-[#7f1d1d]/40 p-3.5 text-xs text-[#fecaca] space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 font-bold text-sm text-white">
            <Skull className="h-5 w-5 text-[#fca5a5] shrink-0" />
            <span>
              {isEn
                ? 'UNIVERSAL TOXICOLOGY LOCK — AI CANNOT GUARANTEE ANY WILD PLANT/MUSHROOM IS SAFE'
                : 'EVRENSEL TOKSİKOLOJİ KİLİDİ — HİÇBİR YAPAY ZEKA MANTARIN/BİTKİNİN YENEBİLİR OLDUĞUNU GARANTİ EDEMEZ!'}
            </span>
          </div>
          <button
            type="button"
            onClick={onOpenPoisonProtocol}
            className="inline-flex items-center gap-1.5 rounded bg-[#ef4444] px-3 py-1.5 text-xs font-bold text-white hover:bg-[#dc2626]"
          >
            <AlertTriangle className="h-3.5 w-3.5" />
            {isEn ? 'Suspected Poisoning Protocol →' : 'Zehirlenme Şüphesi: Acil Protokole Git →'}
          </button>
        </div>
        <p className="leading-relaxed">
          {isEn
            ? 'NO "Universal Edibility Test" works on fungi (silver spoon, peeling cap, snails eating it are LETHAL myths). A single misidentified Amanita or Galerina causes irreversible liver/kidney failure. Keep vomitus/sample of any ingested specimen for emergency hospital teams.'
            : 'Mantarlarda "Evrensel Yenilebilirlik Testi" (gümüş kaşık kararması, soğan, kurdu/böceği olması) İŞE YARAMAZ! Tek bir Amanita/Galerina mantarı veya Baldıran/Acı Çiğdem geri dönüşümsüz organ iflası ve ölüme yol açar. Zehirlenme şüphesinde kusmuğu ve kalan mantar/bitki örneğini mutlaka saklayın.'}
        </p>
      </div>

      {/* Database Status Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <Database className="h-4 w-4 text-[#10b981]" />
          <span className="font-bold text-[#f8fafc]">{isEn ? 'Flora & Fungi Toxicology DB:' : 'Botanik & Mikoloji Kataloğu:'}</span>
          <span className="font-mono text-[#56e5a9]">{(status?.total_count ?? 0).toLocaleString()} {isEn ? 'species' : 'tür'}</span>
          <span className="text-[#94a3b8]">• {(status?.fungi_count ?? 0)} Fungi / {(status?.plant_count ?? 0)} Plantae •</span>
          <span className="font-mono text-[#fca5a5]">{status?.lookalike_links ?? 0} {isEn ? 'Deadly Lookalike pairs' : 'Ölümcül İkiz bağı'}</span>
        </div>
        {status?.images_available && (
          <span className="rounded border border-[#10b981]/50 bg-[#10b981]/10 px-2 py-0.5 text-[10px] text-[#6ee7b7]">
            {isEn ? 'DanishFungi 300px Photos Ready' : 'DanishFungi 300px Fotoğrafları Hazır'}
          </span>
        )}
      </div>

      {/* Stage 1 + Stage 2 Control Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Stage 1: Photo + Morphological Observer */}
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-sm font-bold text-[#f8fafc]">
              <Eye className="inline h-4 w-4 text-[#f59e0b] mr-1.5" />
              {isEn ? 'Stage 1 — Specimen Photo & VLM Observer' : 'Aşama 1 — Örnek Fotoğrafı & VLM Gözlem'}
            </span>
            <span className="rounded-full border border-[#334155] px-2 py-0.5 font-mono text-[10px] text-[#94a3b8]">
              {vlmAvailable ? '--mmproj ON' : (isEn ? 'Botany Filter' : 'Botanik Filtre')}
            </span>
          </div>

          <label className="flex cursor-pointer flex-col items-center justify-center rounded border border-dashed border-[#475569] bg-[#0b1120] p-3 text-center hover:border-[#10b981]">
            <Camera className="h-5 w-5 text-[#10b981] mb-1" />
            <span className="text-xs font-semibold text-[#cbd5e1]">
              {isEn ? 'Upload Cap Underside / Stem Base / Leaf Photo' : 'Şapka Altı (Lamel/Gözenek), Sap Tabanı veya Yaprak Fotoğrafı Yükle'}
            </span>
            <input
              type="file"
              accept="image/*"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handlePhotoUpload(f);
                e.target.value = '';
              }}
            />
          </label>

          {photoUrl && (
            <div className="space-y-2">
              <div className="flex items-start gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2">
                <img src={photoUrl} alt="Specimen preview" className="h-24 w-28 rounded object-contain bg-black" />
                <div className="flex-1 space-y-1.5">
                  <button
                    type="button"
                    disabled={vlmBusy}
                    onClick={inspectSpecimenWithVlm}
                    className="w-full rounded bg-[#10b981] px-2.5 py-1.5 text-[11px] font-bold text-[#0b1120] disabled:opacity-50"
                  >
                    {vlmBusy
                      ? (isEn ? 'Observing features...' : 'Özellikler taranıyor...')
                      : (isEn ? 'Extract Morphological Traits (VLM)' : 'Fotoğraftan Morfolojik Özellik Çıkar (VLM)')}
                  </button>
                  <button
                    type="button"
                    onClick={() => { setPhotoUrl(null); setVlmReport(''); setVlmConfidencePct(null); }}
                    className="w-full rounded border border-[#334155] px-2 py-1 text-[10px] text-[#94a3b8]"
                  >
                    {isEn ? 'Clear Photo' : 'Fotoğrafı Kaldır'}
                  </button>
                </div>
              </div>
              {vlmConfidencePct !== null && (
                <div className={`rounded border px-2.5 py-1.5 text-[11px] font-bold ${
                  vlmConfidencePct < 85
                    ? 'border-[#f59e0b] bg-[#f59e0b]/15 text-[#ffc174]'
                    : 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7dd3fc]'
                }`}>
                  ⚠ {isEn
                    ? `Model Confidence ${vlmConfidencePct}% (<85% LOW CERTAINTY WARNING — Mandatory Stage 2 Lookalike Check Required)`
                    : `Tahmin Güveni %${vlmConfidencePct} (%85 ALTI DÜŞÜK GÜVEN UYARISI — Ölümcül İkiz & Fiziksel Doğrulama Zorunlu)`}
                </div>
              )}
              {vlmReport && (
                <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap rounded border border-[#10b981]/30 bg-[#0b1120] p-2 font-mono text-[10px] text-[#6ee7b7]">
                  {vlmReport}
                </pre>
              )}
            </div>
          )}

          <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-[11px] text-[#94a3b8] space-y-1">
            <div><b className="text-[#fca5a5]">{isEn ? 'Quick Checks:' : 'Hızlı Toksikoloji Aramaları:'}</b></div>
            <div className="flex flex-wrap gap-1.5">
              {[
                ['kuzugobegi', isEn ? 'Morel vs False Morel' : 'Kuzugöbeği vs Sahte'],
                ['yabani sarimsak', isEn ? 'Wild Garlic vs Autumn Crocus' : 'Yabani Sarımsak vs Acı Çiğdem'],
                ['baldiran', isEn ? 'Poison Hemlock' : 'Baldıran'],
                ['koygocuren', isEn ? 'Death Cap' : 'Köygöçüren'],
                ['sari kiz', isEn ? 'Chanterelle vs Jack-O-Lantern' : 'Sarı Kız vs Ağulu'],
              ].map(([term, lbl]) => (
                <button
                  key={term}
                  type="button"
                  onClick={() => { setQ(term); runSearch({ q: term, kingdom: '', gill: '', ring: '', odor: '', edib: '' }); }}
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-0.5 text-[10px] text-[#cbd5e1] hover:border-[#f59e0b]"
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Stage 2 Search & Morphological Checklist */}
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-7">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-sm font-bold text-[#f8fafc]">
              <Leaf className="inline h-4 w-4 text-[#10b981] mr-1.5" />
              {isEn ? 'Stage 2 — Morphological Query & Deadly Lookalikes Filter' : 'Aşama 2 — Tür Arama & Fiziksel Özellik Filtresi'}
            </span>
            <div className="flex gap-1 text-[11px] font-semibold">
              {[
                ['', isEn ? 'All' : 'Tümü'],
                ['Fungi', isEn ? 'Mushrooms (Fungi)' : 'Mantarlar'],
                ['Plantae', isEn ? 'Plants' : 'Bitkiler'],
              ].map(([kv, kl]) => (
                <button
                  key={kv}
                  type="button"
                  onClick={() => setKingdom(kv as '' | 'Fungi' | 'Plantae')}
                  className={`rounded border px-2.5 py-1 ${
                    kingdom === kv ? 'border-[#10b981] bg-[#10b981]/20 text-[#6ee7b7]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'
                  }`}
                >
                  {kl}
                </button>
              ))}
            </div>
          </div>

          <div className="flex gap-2">
            <input
              value={q}
              onChange={(e) => setQ(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && runSearch()}
              placeholder={isEn ? 'Species, Turkish name, toxin (amatoxin), feature...' : 'Tür adı, Türkçe isim, zehir (baldıran, zakkum, amatoksin)...'}
              className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#f8fafc] focus:border-[#10b981] focus:outline-none"
            />
            <button
              type="button"
              disabled={busy}
              onClick={() => runSearch()}
              className="inline-flex items-center gap-1.5 rounded bg-[#10b981] px-4 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#34d399] disabled:opacity-50"
            >
              <Search className="h-3.5 w-3.5" />
              {busy ? (isEn ? 'Checking...' : 'Taranıyor...') : (isEn ? 'Inspect Candidates' : 'Aday & İkizleri Göster')}
            </button>
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 text-xs">
            <select value={gillType} onChange={(e) => setGillType(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
              {GILL_OPTIONS.map((o) => <option key={o.val} value={o.val}>{isEn ? o.en : o.tr}</option>)}
            </select>
            <select value={ringVolva} onChange={(e) => setRingVolva(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
              {RING_VOLVA_OPTIONS.map((o) => <option key={o.val} value={o.val}>{isEn ? o.en : o.tr}</option>)}
            </select>
            <select value={odor} onChange={(e) => setOdor(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
              {ODOR_OPTIONS.map((o) => <option key={o.val} value={o.val}>{isEn ? o.en : o.tr}</option>)}
            </select>
            <select value={edibilityFilter} onChange={(e) => setEdibilityFilter(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
              <option value="">{isEn ? 'All Toxicity Classes' : 'Tüm Toksisite Sınıfları'}</option>
              <option value="deadly_toxic">{isEn ? 'Deadly Toxic Only' : 'Sadece Ölümcül Zehirli Türler'}</option>
              <option value="toxic">{isEn ? 'Toxic Only' : 'Zehirli Türler'}</option>
              <option value="conditional_edible">{isEn ? 'Conditional (Has Lookalikes)' : 'Koşullu (Ölümcül İkiz Kontrollü)'}</option>
            </select>
          </div>
        </div>
      </div>

      {/* Results + Mandatory Lock + Side-by-Side Deadly Lookalikes */}
      {results.length > 0 && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between text-xs text-[#94a3b8]">
            <span>
              <ShieldAlert className="inline h-4 w-4 text-[#f59e0b] mr-1" />
              {isEn ? `Showing ${results.length} candidate species (Ranked safest/deadliest warnings first)` : `${results.length} aday tür listeleniyor (Ölümcül uyarılar en üstte)`}
              {queryMs !== null && <span className="ml-2 font-mono text-[#56e5a9]">({queryMs} ms)</span>}
            </span>
          </div>

          <div className="space-y-3">
            {results.map((sp) => {
              const b = badgeForEdibility(sp.edibility, sp.toxicity_level);
              const isDeadlyOrToxic = sp.toxicity_level >= 2 || sp.edibility === 'deadly_toxic' || sp.edibility === 'toxic';
              const pc = physChecklist[sp.id] || { trait: false, twin: false };
              const unlocked = isDeadlyOrToxic || (Boolean(ackConsumeLock[sp.id]) && pc.trait && pc.twin);
              const thumbUrl = sp.image_ref ? `/api/med/flora-thumb?ref=${encodeURIComponent(sp.image_ref)}` : '';

              return (
                <div
                  key={sp.id}
                  className={`rounded-lg border p-4 text-xs space-y-3 ${
                    isDeadlyOrToxic ? 'border-[#ef4444] bg-[#450a0a]/30' : 'border-[#334155] bg-[#111827]'
                  }`}
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div>
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-base font-bold text-[#f8fafc] italic">{sp.scientific_name}</span>
                        <span className={`rounded border px-2 py-0.5 font-mono text-[10px] font-bold ${b.cls}`}>{b.label}</span>
                        {sp.requires_cooking && (
                          <span className="inline-flex items-center gap-1 rounded border border-[#f97316]/60 bg-[#f97316]/15 px-2 py-0.5 text-[10px] font-bold text-[#fdba74]">
                            <Flame className="h-3 w-3" /> {isEn ? 'TOXIC RAW / MUST COOK' : 'ÇİĞ ZEHİRLİ — PİŞİRME ŞART'}
                          </span>
                        )}
                        {sp.pregnancy_child_unsafe && (
                          <span className="rounded border border-[#ec4899]/60 bg-[#ec4899]/15 px-2 py-0.5 text-[10px] font-bold text-[#f9a8d4]">
                            {isEn ? 'PREGNANCY/CHILD CONTRAINDICATED' : 'HAMİLE / ÇOCUK KONTRENDİKE'}
                          </span>
                        )}
                      </div>
                      <div className="font-semibold text-[#7bd0ff] mt-0.5">
                        {isEn ? (sp.common_name_en || sp.common_name_tr) : (sp.common_name_tr || sp.common_name_en)} • <span className="text-[#94a3b8]">{sp.family} ({sp.kingdom})</span>
                      </div>
                    </div>

                    <div className="flex items-center gap-2">
                      <OfflineTtsButton
                        isEn={isEn}
                        language={isEn ? 'en' : 'tr'}
                        text={`${sp.scientific_name}. ${isEn ? (sp.warnings_en || sp.warnings_tr) : (sp.warnings_tr || sp.warnings_en)}`}
                      />
                    </div>
                  </div>

                  {/* Morphological Traits Row */}
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 rounded border border-[#1e293b] bg-[#0b1120] p-2 font-mono text-[11px]">
                    <div><span className="text-[#94a3b8]">{isEn ? 'Gills/Leaf:' : 'Lamel/Yaprak:'}</span> <span className="text-[#f8fafc]">{sp.gill_type || sp.leaf_arrangement || '—'}</span></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Spore/Latex:' : 'Spor/Özsu:'}</span> <span className="text-[#f8fafc]">{sp.spore_print || sp.latex_bruising || '—'}</span></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Ring/Volva:' : 'Yüzük/Çanak:'}</span> <span className="text-[#ffc174]">{sp.ring_volva || '—'}</span></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Odor:' : 'Koku:'}</span> <span className="text-[#f8fafc]">{sp.odor || '—'}</span></div>
                  </div>

                  {thumbUrl && !hiddenThumbs[sp.id] && (
                    <div className="flex items-center gap-3 rounded border border-[#1e293b] bg-black/50 p-2">
                      <img
                        src={thumbUrl}
                        alt={sp.scientific_name}
                        onError={() => setHiddenThumbs((p) => ({ ...p, [sp.id]: true }))}
                        className="h-24 w-28 rounded object-contain bg-black"
                      />
                      <span className="text-[11px] text-[#94a3b8]">DanishFungi DF20 Reference Photo ({sp.habitat})</span>
                    </div>
                  )}

                  {/* Stage 2 Toxicology Unlock Gate (For Non-Deadly Reference Species) */}
                  {!unlocked ? (
                    <div className="rounded-lg border-2 border-[#f59e0b] bg-[#451a03]/45 p-3 space-y-2 text-[#fde68a]">
                      <div className="flex items-center gap-2 font-bold">
                        <Lock className="h-4 w-4 text-[#fbbf24]" />
                        <span>
                          {isEn
                            ? 'STAGE 2 SAFETY LOCK — Complete Physical Checks & Disclaimer Before Viewing Detail Card'
                            : '2. AŞAMA TOKSİKOLOJİ KİLİDİ — Detay Kartını Açmak İçin Fiziksel Kontrol & Onay Zorunludur'}
                        </span>
                      </div>
                      <button type="button" onClick={() => togglePhys(sp.id, 'trait')} className="flex items-center gap-2 text-left text-xs">
                        {pc.trait ? <CheckSquare className="h-4 w-4 text-[#10b981] shrink-0" /> : <Square className="h-4 w-4 shrink-0" />}
                        <span>{isEn ? `Physical traits checked (${sp.key_diff_en || sp.odor || 'stem/gills/spores'})` : `Fiziksel ayırt edici özellikler kontrol edildi (spor izi / kesit renk-koku / sap)`}</span>
                      </button>
                      <button type="button" onClick={() => togglePhys(sp.id, 'twin')} className="flex items-center gap-2 text-left text-xs">
                        {pc.twin ? <CheckSquare className="h-4 w-4 text-[#10b981] shrink-0" /> : <Square className="h-4 w-4 shrink-0" />}
                        <span>{isEn ? 'All Deadly Lookalikes listed below have been physically excluded' : 'Aşağıdaki tüm Ölümcül İkiz türleri tek tek fiziksel olarak dışlandı'}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setAckConsumeLock((p) => ({ ...p, [sp.id]: !p[sp.id] }))}
                        className="flex items-center gap-2 text-left text-xs font-bold text-white"
                      >
                        {ackConsumeLock[sp.id] ? <CheckSquare className="h-4 w-4 text-[#10b981] shrink-0" /> : <Square className="h-4 w-4 shrink-0" />}
                        <span>
                          {isEn
                            ? 'I acknowledge I will NOT consume any specimen based solely on visual/AI prediction.'
                            : '"Yalnızca görsel tahmine dayanarak tüketmeyeceğimi kabul ediyorum."'}
                        </span>
                      </button>
                    </div>
                  ) : (
                    <div className="space-y-2">
                      {!isDeadlyOrToxic && (
                        <div className="inline-flex items-center gap-1 rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2 py-0.5 text-[10px] font-bold text-[#6ee7b7]">
                          <Unlock className="h-3 w-3" /> {isEn ? 'Stage 2 Checklist Completed (Still NOT a consumption guarantee!)' : 'Aşama 2 Kontrolü Tamamlandı (Yine de tüketim garantisi DEĞİLDİR!)'}
                        </div>
                      )}
                      {sp.symptoms_toxin && (
                        <div className="rounded border border-[#ef4444]/60 bg-[#0b1120] p-2.5 text-[#fecaca]">
                          <b>{isEn ? 'Toxicology / Key Hazard:' : 'Toksikoloji / Kritik Risk:'}</b> {sp.symptoms_toxin}
                        </div>
                      )}
                      <div className="text-[#e2e8f0] leading-relaxed">
                        <b>{isEn ? 'Distinguishing Features:' : 'Ayırt Edici Özellikler:'}</b> {isEn ? (sp.key_diff_en || sp.key_diff_tr) : (sp.key_diff_tr || sp.key_diff_en)}
                      </div>
                      <div className="text-[#fde68a] leading-relaxed">
                        {isEn ? (sp.warnings_en || sp.warnings_tr) : (sp.warnings_tr || sp.warnings_en)}
                      </div>
                    </div>
                  )}

                  {/* Mandatory Side-by-Side Deadly Lookalikes Comparison (Always Visible Even When Locked!) */}
                  {sp.deadly_lookalikes.length > 0 && (
                    <div className="rounded-lg border-2 border-[#ef4444]/80 bg-[#0b1120] p-3 space-y-2">
                      <div className="flex items-center justify-between gap-2 text-xs font-bold text-[#fca5a5]">
                        <span><Skull className="inline h-4 w-4 mr-1" />{isEn ? 'DEADLY LOOKALIKES — SIDE-BY-SIDE COMPARISON:' : 'ÖLÜMCÜL İKİZLER (DEADLY LOOKALIKES) — YAN YANA KIYASLAMA:'}</span>
                        <button type="button" onClick={onOpenPoisonProtocol} className="underline text-[#f87171]">
                          {isEn ? 'Poisoning First Aid →' : 'Zehirlenme Protokolü →'}
                        </button>
                      </div>
                      <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                        {sp.deadly_lookalikes.map((twin) => (
                          <div key={twin.id} className="rounded border border-[#ef4444]/60 bg-[#450a0a]/45 p-2.5 space-y-1">
                            <div className="flex items-center justify-between gap-1">
                              <span className="font-bold text-white italic">{twin.scientific_name}</span>
                              <span className="rounded bg-[#dc2626] px-1.5 py-0.5 text-[9px] font-bold text-white">
                                {twin.toxicity_level >= 3 ? (isEn ? 'FATAL' : 'ÖLÜMCÜL') : (isEn ? 'TOXIC' : 'ZEHİRLİ')}
                              </span>
                            </div>
                            <div className="text-[#fca5a5] font-semibold">
                              {isEn ? (twin.common_name_en || twin.common_name_tr) : (twin.common_name_tr || twin.common_name_en)}
                            </div>
                            <div className="text-[#e2e8f0] leading-snug">
                              {isEn ? (twin.key_diff_en || twin.key_diff_tr) : (twin.key_diff_tr || twin.key_diff_en)}
                            </div>
                            {twin.symptoms_toxin && (
                              <div className="text-[11px] text-[#fecaca] font-semibold">{twin.symptoms_toxin}</div>
                            )}
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

