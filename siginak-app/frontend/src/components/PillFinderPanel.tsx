import { useEffect, useState } from 'react';
import {
  AlertTriangle, Camera, CheckSquare, Database, Eye, Image as ImageIcon,
  Pill, RefreshCw, ScanBarcode, Search, ShieldAlert, Square
} from 'lucide-react';
import { BarcodeScanner } from './BarcodeScanner';
import { OfflineTtsButton } from './OfflineTtsButton';
import type { ParsedBarcode } from '../utils/gs1Parser';
import { compressImageToDataUrl } from '../utils/imageUtils';
import type { StockDraft } from './FamilyHealthVault';

export interface PillRecord {
  id: number;
  country: string;
  gtin: string;
  ndc: string;
  name: string;
  active_ingredient: string;
  strength: string;
  dosage_form: string;
  shape: string;
  color: string;
  imprint: string;
  score: string;
  size_mm: number | null;
  warnings_tr: string;
  warnings_en: string;
  contraindications: string;
  source: string;
  high_risk_class: string;
  dea_schedule: string;
  image_ref: string;
}

interface PillStatusInfo {
  ok?: boolean;
  exists?: boolean;
  total_count?: number;
  tr_count?: number;
  us_count?: number;
  imprint_count?: number;
  seed_only?: boolean;
  images_available?: boolean;
  sources?: string;
}

interface PillFinderPanelProps {
  isEn: boolean;
  onAddStockItem?: (draft: StockDraft) => void;
}

const SHAPE_OPTIONS = [
  { val: '', tr: 'Tüm Şekiller', en: 'All Shapes' },
  { val: 'oval', tr: 'Oval', en: 'Oval' },
  { val: 'round', tr: 'Yuvarlak', en: 'Round' },
  { val: 'capsule', tr: 'Kapsül', en: 'Capsule' },
  { val: 'oblong', tr: 'Uzun / Oblong', en: 'Oblong' },
  { val: 'triangle', tr: 'Üçgen', en: 'Triangle' },
  { val: 'square', tr: 'Kare', en: 'Square' },
];

const COLOR_OPTIONS = [
  { val: '', tr: 'Tüm Renkler', en: 'All Colors', dot: 'bg-slate-400' },
  { val: 'beyaz', tr: 'Beyaz', en: 'White', dot: 'bg-white border border-slate-400' },
  { val: 'mavi', tr: 'Mavi', en: 'Blue', dot: 'bg-sky-500' },
  { val: 'pembe', tr: 'Pembe', en: 'Pink', dot: 'bg-pink-400' },
  { val: 'sari', tr: 'Sarı', en: 'Yellow', dot: 'bg-yellow-400' },
  { val: 'kirmizi', tr: 'Kırmızı', en: 'Red', dot: 'bg-red-500' },
  { val: 'yesil', tr: 'Yeşil', en: 'Green', dot: 'bg-emerald-500' },
  { val: 'kahverengi', tr: 'Kahverengi', en: 'Brown', dot: 'bg-amber-800' },
  { val: 'turuncu', tr: 'Turuncu', en: 'Orange', dot: 'bg-orange-500' },
];

function extractVlmAttr(text: string, label: string): string {
  const re = new RegExp(`(?:\\*?${label}\\*?\\s*[:=]\\s*)([^\\n|;]+)`, 'i');
  const m = text.match(re);
  if (!m) return '';
  const v = m[1].trim().replace(/^["'`]+|["'`]+$/g, '');
  return /^(?:none|yok|unknown|bilinmiyor|n\/a|-)$/i.test(v) ? '' : v;
}

export function PillFinderPanel({ isEn, onAddStockItem }: PillFinderPanelProps) {
  const [status, setStatus] = useState<PillStatusInfo | null>(null);
  const [mode, setMode] = useState<'search' | 'barcode'>('search');

  const [q, setQ] = useState('');
  const [imprint, setImprint] = useState('');
  const [shape, setShape] = useState('');
  const [color, setColor] = useState('');
  const [country, setCountry] = useState('');

  const [hits, setHits] = useState<PillRecord[]>([]);
  const [busy, setBusy] = useState(false);
  const [queryMs, setQueryMs] = useState<number | null>(null);
  const [matchMode, setMatchMode] = useState<'none' | 'gtin' | 'imprint' | 'similar'>('none');
  const [lastBarcode, setLastBarcode] = useState<ParsedBarcode | null>(null);

  const [pillPhotoUrl, setPillPhotoUrl] = useState<string | null>(null);
  const [vlmAvailable, setVlmAvailable] = useState(false);
  const [vlmBusy, setVlmBusy] = useState(false);
  const [vlmReport, setVlmReport] = useState('');
  const [hiddenThumbs, setHiddenThumbs] = useState<Record<number, boolean>>({});
  const [verifiedMap, setVerifiedMap] = useState<Record<number, { imp: boolean; look: boolean; exp: boolean }>>({});

  useEffect(() => {
    fetch('/api/med/pill-status')
      .then((r) => r.json())
      .then((j) => setStatus(j))
      .catch(() => {});
    fetch('/api/ai/vision-status')
      .then((r) => r.json())
      .then((j) => setVlmAvailable(Boolean(j?.vision_ready || j?.mmproj)))
      .catch(() => {});
  }, []);

  const runSearch = async (opts?: {
    q?: string;
    gtin?: string;
    imprint?: string;
    shape?: string;
    color?: string;
    country?: string;
  }) => {
    const qV = opts?.q ?? q;
    const gtinV = opts?.gtin ?? '';
    const impV = opts?.imprint ?? imprint;
    const shpV = opts?.shape ?? shape;
    const colV = opts?.color ?? color;
    const cntV = opts?.country ?? country;

    if (!qV.trim() && !gtinV.trim() && !impV.trim() && !shpV && !colV) {
      return;
    }
    setBusy(true);
    try {
      const sp = new URLSearchParams();
      if (qV.trim()) sp.set('q', qV.trim());
      if (gtinV.trim()) sp.set('gtin', gtinV.trim());
      if (impV.trim()) sp.set('imprint', impV.trim());
      if (shpV) sp.set('shape', shpV);
      if (colV) sp.set('color', colV);
      if (cntV) sp.set('country', cntV);
      sp.set('limit', '20');

      const r = await fetch(`/api/med/pill-search?${sp.toString()}`);
      const j = await r.json();
      const rows: PillRecord[] = Array.isArray(j?.results) ? j.results : [];
      setHits(rows);
      setQueryMs(typeof j?.query_ms === 'number' ? j.query_ms : null);
      if (gtinV.trim()) {
        setMatchMode('gtin');
      } else if (impV.trim()) {
        const cleanImp = impV.replace(/[^a-z0-9]/gi, '').toLowerCase();
        const exact = rows.some((d) => d.imprint.replace(/[^a-z0-9]/gi, '').toLowerCase() === cleanImp);
        setMatchMode(exact ? 'imprint' : 'similar');
      } else {
        setMatchMode('similar');
      }
    } catch {
      setHits([]);
    }
    setBusy(false);
  };

  const handleBarcodeDecoded = async (parsed: ParsedBarcode) => {
    setLastBarcode(parsed);
    const code = parsed.gtin14 || parsed.ean13 || parsed.raw.trim();
    if (!code) return;
    await runSearch(parsed.gtin14 ? { gtin: parsed.gtin14, q: '' } : { q: code, gtin: '' });
  };

  const handlePhotoSelect = async (file: File) => {
    try {
      const dataUrl = await compressImageToDataUrl(file, 1024);
      setPillPhotoUrl(dataUrl);
      setVlmReport('');
    } catch {
      // Ignore invalid image files cleanly
    }
  };

  const analyzePhotoWithVlm = async () => {
    if (!pillPhotoUrl || vlmBusy) return;
    setVlmBusy(true);
    setVlmReport('');
    try {
      const r = await fetch('/api/ai/chat-stream', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          query:
            'Inspect this tablet/capsule image strictly visually. Report ONLY what you physically observe using these exact lines:\n' +
            'IMPRINT: <letters/digits stamped or printed on the pill, or UNKNOWN>\n' +
            'SHAPE: <one of: oval, round, capsule, oblong, triangle, square, or UNKNOWN>\n' +
            'COLOR: <main color in English e.g. white, blue, pink, yellow, red, green, brown, orange>\n' +
            'SCORE: <0, 1, or 2 score lines>\n' +
            'Do NOT guess drug identity if text/imprint is blurry or illegible.',
          use_rag: false,
          images: [pillPhotoUrl],
          persona_system:
            'You are a careful optical pill-attribute observer. Report ONLY visible stamp letters/digits, shape, color, and score lines. Never hallucinate illegible markings.',
        }),
      });
      if (!r.ok || !r.body) {
        setVlmReport(isEn ? 'Local VLM (--mmproj) offline; use manual Imprint/Shape/Color fields.' : 'Yerel VLM (--mmproj) kapalı; aşağıdaki Kazıma/Şekil/Renk alanlarını elle seçin.');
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
      const extImp = extractVlmAttr(acc, 'IMPRINT');
      const extShape = extractVlmAttr(acc, 'SHAPE').toLowerCase();
      const extColor = extractVlmAttr(acc, 'COLOR').toLowerCase();
      if (extImp) setImprint(extImp);
      if (extShape && SHAPE_OPTIONS.some((s) => s.val === extShape)) setShape(extShape);
      const colorMap: Record<string, string> = {
        white: 'beyaz', blue: 'mavi', pink: 'pembe', yellow: 'sari',
        red: 'kirmizi', green: 'yesil', brown: 'kahverengi', orange: 'turuncu',
      };
      const mappedCol = colorMap[extColor] || '';
      if (mappedCol) setColor(mappedCol);
      if (extImp || extShape || mappedCol) {
        await runSearch({
          imprint: extImp || imprint,
          shape: extShape || shape,
          color: mappedCol || color,
          q: '',
          gtin: '',
        });
      }
    } catch {
      setVlmReport(isEn ? 'Vision request failed.' : 'Görsel analiz isteği başarısız oldu.');
    }
    setVlmBusy(false);
  };

  const toggleVerify = (id: number, key: 'imp' | 'look' | 'exp') => {
    setVerifiedMap((prev) => {
      const cur = prev[id] || { imp: false, look: false, exp: false };
      return { ...prev, [id]: { ...cur, [key]: !cur[key] } };
    });
  };

  return (
    <div className="space-y-4">
      {/* Non-removable Mandatory Safety Banner (Spec 1.3.1) */}
      <div className="rounded-lg border-2 border-[#dc2626] bg-[#7f1d1d]/35 p-3.5 text-xs text-[#fecaca] space-y-1">
        <div className="flex items-center gap-2 font-bold text-sm text-white">
          <ShieldAlert className="h-5 w-5 text-[#fca5a5] shrink-0" />
          <span>
            {isEn
              ? 'MANDATORY MEDICAL SHIELD — NOT A PHARMACIST OR PHYSICIAN DIAGNOSIS'
              : 'ZORUNLU TIBBİ GÜVENLİK KALKANI — ECZACI / HEKİM TEŞHİSİ YERİNE GEÇMEZ'}
          </span>
        </div>
        <p className="leading-relaxed">
          {isEn
            ? 'This module never replaces pharmacist or physician verification. Damaged, damp, crumbling, or faded-imprint tablets must NEVER be taken based solely on visual similarity. Always physically confirm imprint, strength (mg), and expiration date.'
            : 'Bu modül eczacı veya hekim teşhisinin yerini almaz. Ambalajı bozulmuş, nemlenmiş veya baskısı silik tabletler yalnızca görsel benzerliğe dayanarak KESİNLİKLE alınmamalıdır. Kazıma kodunu, mg dozunu ve SKT tarihini fiziksel olarak doğrulayın.'}
        </p>
      </div>

      {/* Offline SQLite DB Status + Mode Switch */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <Database className="h-4 w-4 text-[#38bdf8]" />
          <span className="font-bold text-[#f8fafc]">
            {isEn ? 'Offline Drug Catalog:' : 'Çevrimdışı İlaç Veritabanı:'}
          </span>
          <span className="font-mono text-[#56e5a9]">
            {(status?.total_count ?? 0).toLocaleString()} {isEn ? 'records' : 'kayıt'}
          </span>
          {status?.seed_only && (
            <span className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-2 py-0.5 text-[10px] text-[#ffc174]">
              {isEn ? 'Emergency Seed (download full 100K+ catalog in Setup)' : 'Acil Çekirdek Tohum (Kurulumdan 100K+ tam katalog indirilebilir)'}
            </span>
          )}
          {status?.images_available && (
            <span className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2 py-0.5 text-[10px] text-[#6ee7b7]">
              {isEn ? 'NIH Pillbox Photos Ready' : 'NIH Pillbox Fotoğrafları Hazır'}
            </span>
          )}
        </div>

        <div className="flex gap-1.5 font-semibold">
          <button
            type="button"
            onClick={() => setMode('search')}
            className={`inline-flex items-center gap-1.5 rounded border px-3 py-1.5 ${
              mode === 'search' ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
            }`}
          >
            <Search className="h-3.5 w-3.5" />
            {isEn ? 'Stage 1B/2: Imprint, Shape & Photo' : 'Aşama 1B/2: Kazıma, Şekil-Renk & Fotoğraf'}
          </button>
          <button
            type="button"
            onClick={() => setMode('barcode')}
            className={`inline-flex items-center gap-1.5 rounded border px-3 py-1.5 ${
              mode === 'barcode' ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
            }`}
          >
            <ScanBarcode className="h-3.5 w-3.5" />
            {isEn ? 'Stage 1A: Barcode & İTS 2D Karekod' : 'Aşama 1A: Barkod & İTS Karekod'}
          </button>
        </div>
      </div>

      {mode === 'barcode' ? (
        <BarcodeScanner isEn={isEn} onDecoded={handleBarcodeDecoded} />
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Stage 1B: Physical Imprint + Shape + Color + Keyword Query */}
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-7">
            <div className="text-sm font-bold text-[#f8fafc]">
              <Pill className="inline h-4 w-4 text-[#f59e0b] mr-1.5" />
              {isEn ? 'Stage 1B — Imprint, Appearance & Name Query (<50 ms)' : 'Aşama 1B — Kazıma (Imprint), Fiziksel Görünüm & Etken Madde (<50 ms)'}
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div>
                <label className="block text-[11px] font-semibold text-[#94a3b8] mb-1">
                  {isEn ? 'Tablet Imprint / Stamp Code' : 'Tablet Üstündeki Kazıma / Yazı (Imprint)'}
                </label>
                <input
                  value={imprint}
                  onChange={(e) => setImprint(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && runSearch()}
                  placeholder={isEn ? 'e.g. M367, PAROL, PD 155, I63' : 'örn. PAROL, M367, I63, DIA 60'}
                  className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-xs text-[#f8fafc] focus:border-[#38bdf8] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11px] font-semibold text-[#94a3b8] mb-1">
                  {isEn ? 'Brand, Active Ingredient or Symptom' : 'İlaç Adı, Etken Madde veya Belirti'}
                </label>
                <input
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && runSearch()}
                  placeholder={isEn ? 'e.g. Acetaminophen, Augmentin, Digoxin' : 'örn. PAROL, Augmentin, digoksin, ağrı'}
                  className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#f8fafc] focus:border-[#38bdf8] focus:outline-none"
                />
              </div>
            </div>

            {/* Shape & Color Selectors */}
            <div className="space-y-1.5">
              <div className="text-[11px] font-semibold text-[#94a3b8]">{isEn ? 'Shape' : 'Şekil'}</div>
              <div className="flex flex-wrap gap-1.5">
                {SHAPE_OPTIONS.map((s) => (
                  <button
                    key={s.val}
                    type="button"
                    onClick={() => setShape(s.val)}
                    className={`rounded border px-2 py-1 text-[11px] ${
                      shape === s.val ? 'border-[#f59e0b] bg-[#f59e0b]/20 font-bold text-[#ffc174]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                    }`}
                  >
                    {isEn ? s.en : s.tr}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-1.5">
              <div className="text-[11px] font-semibold text-[#94a3b8]">{isEn ? 'Color' : 'Renk'}</div>
              <div className="flex flex-wrap gap-1.5">
                {COLOR_OPTIONS.map((c) => (
                  <button
                    key={c.val}
                    type="button"
                    onClick={() => setColor(c.val)}
                    className={`inline-flex items-center gap-1.5 rounded border px-2 py-1 text-[11px] ${
                      color === c.val ? 'border-[#38bdf8] bg-[#38bdf8]/20 font-bold text-[#7dd3fc]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                    }`}
                  >
                    <span className={`inline-block h-2.5 w-2.5 rounded-full ${c.dot}`} />
                    {isEn ? c.en : c.tr}
                  </button>
                ))}
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
              <div className="flex items-center gap-1.5 text-[11px]">
                <span className="text-[#94a3b8]">{isEn ? 'Source:' : 'Bölge:'}</span>
                {[
                  ['', isEn ? 'All' : 'Tümü'],
                  ['TR', 'TR (TİTCK)'],
                  ['US', 'US (FDA/Pillbox)'],
                ].map(([cv, cl]) => (
                  <button
                    key={cv}
                    type="button"
                    onClick={() => setCountry(cv)}
                    className={`rounded border px-2 py-0.5 ${
                      country === cv ? 'border-[#10b981] bg-[#10b981]/20 text-[#6ee7b7]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'
                    }`}
                  >
                    {cl}
                  </button>
                ))}
              </div>

              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setQ(''); setImprint(''); setShape(''); setColor(''); setCountry('');
                    setHits([]); setMatchMode('none'); setLastBarcode(null);
                  }}
                  className="rounded border border-[#334155] px-2.5 py-1.5 text-xs text-[#94a3b8] hover:text-white"
                >
                  {isEn ? 'Clear' : 'Temizle'}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => runSearch()}
                  className="inline-flex items-center gap-1.5 rounded bg-[#f59e0b] px-4 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
                >
                  <Search className="h-3.5 w-3.5" />
                  {busy ? (isEn ? 'Searching...' : 'Aranıyor...') : (isEn ? 'Find Candidates' : 'Olası İlaçları Bul')}
                </button>
              </div>
            </div>
          </div>

          {/* Stage 2: Tablet Photo + Optional Local VLM (--mmproj) Helper */}
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-5 flex flex-col justify-between">
            <div className="space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="text-sm font-bold text-[#f8fafc]">
                  <Eye className="inline h-4 w-4 text-[#10b981] mr-1.5" />
                  {isEn ? 'Stage 2 — Tablet Photo & Visual Check' : 'Aşama 2 — Tablet Fotoğrafı & Görsel Ön Analiz'}
                </span>
                <span className={`rounded-full px-2 py-0.5 font-mono text-[10px] border ${
                  vlmAvailable ? 'border-[#10b981]/50 bg-[#10b981]/10 text-[#6ee7b7]' : 'border-[#334155] text-[#94a3b8]'
                }`}>
                  {vlmAvailable ? '--mmproj ON' : (isEn ? 'Visual Compare' : 'Görsel Karşılaştırma')}
                </span>
              </div>

              <label className="flex cursor-pointer flex-col items-center justify-center rounded border border-dashed border-[#475569] bg-[#0b1120] p-3 text-center hover:border-[#38bdf8]">
                <Camera className="h-5 w-5 text-[#38bdf8] mb-1" />
                <span className="text-xs font-semibold text-[#cbd5e1]">
                  {isEn ? 'Upload / Take Tablet Photo (for VLM & side-by-side compare)' : 'Tablet / Kapsül Fotoğrafı Yükle (VLM + Yan Yana Doğrulama)'}
                </span>
                <input
                  type="file"
                  accept="image/*"
                  className="hidden"
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    if (f) handlePhotoSelect(f);
                    e.target.value = '';
                  }}
                />
              </label>

              {pillPhotoUrl && (
                <div className="space-y-2">
                  <div className="flex items-start gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2">
                    <img src={pillPhotoUrl} alt="Uploaded tablet" className="h-24 w-28 rounded object-contain bg-black" />
                    <div className="flex-1 space-y-1.5">
                      <button
                        type="button"
                        disabled={vlmBusy}
                        onClick={analyzePhotoWithVlm}
                        className="w-full rounded bg-[#10b981] px-2.5 py-1.5 text-[11px] font-bold text-[#0b1120] hover:bg-[#34d399] disabled:opacity-50"
                      >
                        {vlmBusy
                          ? (isEn ? 'Reading Imprint/Shape...' : 'VLM Kazıma/Şekil Okuyor...')
                          : (isEn ? 'Extract Imprint & Shape (Local VLM)' : 'Fotoğraftan Kazıma & Şekil Oku (Yerel VLM)')}
                      </button>
                      <button
                        type="button"
                        onClick={() => { setPillPhotoUrl(null); setVlmReport(''); }}
                        className="w-full rounded border border-[#334155] px-2 py-1 text-[10px] text-[#94a3b8]"
                      >
                        {isEn ? 'Remove Photo' : 'Fotoğrafı Kaldır'}
                      </button>
                    </div>
                  </div>
                  {vlmReport && (
                    <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap rounded border border-[#38bdf8]/30 bg-[#0b1120] p-2 font-mono text-[10px] text-[#7dd3fc]">
                      {vlmReport}
                    </pre>
                  )}
                </div>
              )}
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-[11px] text-[#94a3b8]">
              {isEn
                ? 'Quick examples: PAROL • M367 • AUGMENTIN • digoksin • oval + beyaz'
                : 'Örnek sorgular: PAROL • M367 • AUGMENTIN • digoksin • coumadin • Mavi + Oval'}
            </div>
          </div>
        </div>
      )}

      {/* Results Area with Uncertainty Framing & 2-Stage Verification Lock */}
      {(matchMode !== 'none' || hits.length > 0) && (
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
                <Pill className="h-4 w-4 text-[#38bdf8]" />
                <span>
                  {matchMode === 'gtin'
                    ? (isEn ? 'Barcode / GTIN Record Matches' : 'Barkod / GTIN Eşleşmeleri')
                    : matchMode === 'imprint'
                      ? (isEn ? 'Imprint Candidates — Physically Confirm Shape, Score & Diameter' : 'Kazıma Eşleşmesi — Şekil, Çentik ve Çapı (mm) Fiziksel Olarak Kontrol Edin')
                      : (isEn ? 'Possible Similar Tablets — NOT a Confirmed Match (Verify Imprint & Diameter)' : 'Olası Benzer Tabletler — KESİN EŞLEŞME DEĞİLDİR (Kazımayı ve Çapı Fiziksel Olarak Kontrol Edin)')}
                </span>
                {queryMs !== null && <span className="font-mono text-xs text-[#56e5a9]">({queryMs} ms)</span>}
              </div>
              {lastBarcode && lastBarcode.expiryStatus === 'expired' && (
                <div className="mt-1 inline-flex items-center gap-1 rounded bg-[#ef4444] px-2 py-0.5 text-xs font-bold text-white">
                  <AlertTriangle className="h-3.5 w-3.5" />
                  {isEn ? `SCANNED BOX EXPIRED (${lastBarcode.expiryIso}) — DO NOT ADMINISTER` : `OKUTULAN KUTU SKT GEÇMİŞTİR (${lastBarcode.expiryIso}) — KULLANMAYIN!`}
                </div>
              )}
            </div>
            <button
              type="button"
              onClick={() => runSearch()}
              className="inline-flex items-center gap-1 rounded border border-[#334155] px-2.5 py-1 text-xs text-[#cbd5e1]"
            >
              <RefreshCw className="h-3 w-3" /> {hits.length}
            </button>
          </div>

          {hits.length === 0 && !busy && (
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs text-[#94a3b8]">
              {isEn
                ? 'No matching candidate found in local SQLite index. Broaden shape/color filters or try active ingredient spelling.'
                : 'Yerel veritabanında eşleşen kayıt bulunamadı. Şekil/renk filtresini gevşetin veya etken madde / barkod ile deneyin.'}
            </div>
          )}

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {hits.map((drug) => {
              const ver = verifiedMap[drug.id] || { imp: false, look: false, exp: false };
              const allChecked = ver.imp && ver.look && ver.exp;
              const thumbUrl = (drug.image_ref || drug.ndc)
                ? `/api/med/pill-thumb?ndc=${encodeURIComponent(drug.ndc || '')}&ref=${encodeURIComponent(drug.image_ref || '')}`
                : '';

              return (
                <div
                  key={drug.id}
                  className={`rounded-lg border p-3.5 text-xs space-y-2.5 ${
                    drug.high_risk_class
                      ? 'border-[#ef4444]/80 bg-[#450a0a]/35'
                      : 'border-[#334155] bg-[#0b1120]'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="space-y-0.5">
                      <div className="font-bold text-sm text-[#f8fafc]">{drug.name}</div>
                      <div className="font-semibold text-[#7bd0ff]">
                        {drug.active_ingredient || '—'} {drug.strength ? `• ${drug.strength}` : ''}
                      </div>
                      <div className="text-[11px] text-[#94a3b8] font-mono">
                        {drug.country} • {drug.source} • {drug.gtin || drug.ndc || '—'}
                      </div>
                    </div>
                    <OfflineTtsButton
                      isEn={isEn}
                      language={isEn ? 'en' : 'tr'}
                      text={`${drug.name}. ${drug.active_ingredient}. ${isEn ? (drug.warnings_en || drug.warnings_tr) : (drug.warnings_tr || drug.warnings_en)}`}
                    />
                  </div>

                  {/* High-Risk Medication Alert Banner (Spec 1.3.2) */}
                  {drug.high_risk_class && (
                    <div className="rounded border-2 border-[#ef4444] bg-[#dc2626]/25 px-2.5 py-2 font-bold text-[#fecaca] flex items-start gap-2">
                      <AlertTriangle className="h-4 w-4 text-[#fca5a5] shrink-0 mt-0.5" />
                      <div>
                        {isEn ? 'CRITICAL HIGH-RISK MEDICATION CLASS:' : 'KRİTİK YÜKSEK RİSKLİ İLAÇ SINIFI:'}{' '}
                        <span className="font-mono uppercase">{drug.high_risk_class}</span>
                        {drug.dea_schedule ? ` (Schedule ${drug.dea_schedule})` : ''}
                      </div>
                    </div>
                  )}

                  {/* Physical Attributes + Reference Photo vs Uploaded Photo */}
                  <div className="grid grid-cols-2 gap-2 rounded border border-[#1e293b] bg-[#111827] p-2 font-mono text-[11px]">
                    <div><span className="text-[#94a3b8]">{isEn ? 'Imprint:' : 'Kazıma:'}</span> <b className="text-[#ffc174]">{drug.imprint || '—'}</b></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Shape:' : 'Şekil:'}</span> <span className="text-[#f8fafc]">{drug.shape || drug.dosage_form || '—'}</span></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Color:' : 'Renk:'}</span> <span className="text-[#f8fafc]">{drug.color || '—'}</span></div>
                    <div><span className="text-[#94a3b8]">{isEn ? 'Score / mm:' : 'Çentik / Çap:'}</span> <span className="text-[#f8fafc]">{drug.score || '—'}{drug.size_mm ? ` / ${drug.size_mm} mm` : ''}</span></div>
                  </div>

                  {(pillPhotoUrl || (thumbUrl && !hiddenThumbs[drug.id])) && (
                    <div className="flex items-center gap-2 rounded border border-[#1e293b] bg-black/40 p-2">
                      {pillPhotoUrl && (
                        <div className="text-center">
                          <img src={pillPhotoUrl} alt="User tablet" className="h-16 w-20 rounded object-contain bg-black" />
                          <div className="text-[10px] text-[#94a3b8] mt-0.5">{isEn ? 'Your Photo' : 'Sizin Fotoğraf'}</div>
                        </div>
                      )}
                      {thumbUrl && !hiddenThumbs[drug.id] && (
                        <div className="text-center">
                          <img
                            src={thumbUrl}
                            alt={drug.name}
                            onError={() => setHiddenThumbs((p) => ({ ...p, [drug.id]: true }))}
                            className="h-16 w-20 rounded object-contain bg-black"
                          />
                          <div className="inline-flex items-center gap-1 text-[10px] text-[#6ee7b7] mt-0.5">
                            <ImageIcon className="h-3 w-3" /> {isEn ? 'NIH Ref' : 'NIH Referans'}
                          </div>
                        </div>
                      )}
                    </div>
                  )}

                  <div className="text-[#e2e8f0] whitespace-pre-line leading-relaxed">
                    {isEn ? (drug.warnings_en || drug.warnings_tr || 'Verify monograph details.') : (drug.warnings_tr || drug.warnings_en || 'KÜB / KT detaylarını doğrulayın.')}
                  </div>
                  {drug.contraindications && (
                    <div className="text-[11px] text-[#fca5a5]">
                      <b>{isEn ? 'Contraindications:' : 'Kontrendikasyonlar:'}</b> {drug.contraindications}
                    </div>
                  )}

                  {/* Stage 2 Mandatory Human Physical Verification Checklist */}
                  <div className="rounded border border-[#334155] bg-[#111827] p-2.5 space-y-1">
                    <div className="flex items-center justify-between text-[11px] font-bold text-[#7bd0ff]">
                      <span>{isEn ? 'Stage 2 — Physical Verification Lock:' : 'Aşama 2 — Fiziksel Doğrulama Kontrolü:'}</span>
                      {allChecked && (
                        <span className="rounded bg-[#10b981]/20 px-1.5 py-0.5 text-[10px] text-[#56e5a9]">
                          {isEn ? 'Physically Checked' : 'Fiziksel Doğrulandı'}
                        </span>
                      )}
                    </div>
                    {[
                      ['imp', isEn ? `Imprint matches physically (${drug.imprint || 'pack label'})` : `Kazıma / ambalaj yazısını birebir doğruladım (${drug.imprint || 'kutu'})`],
                      ['look', isEn ? `Color, shape & diameter (${drug.size_mm ? drug.size_mm + 'mm' : 'visual'}) match` : `Renk, şekil ve boyut/çentik yapısını doğruladım`],
                      ['exp', isEn ? 'Intact pill/pack, valid expiry (SKT) & no patient allergy' : 'Tablet bozulmamış/nemlenmemiş, SKT geçerli ve alerji öyküsü yok'],
                    ].map(([k, lbl]: any) => (
                      <button
                        key={k}
                        type="button"
                        onClick={() => toggleVerify(drug.id, k)}
                        className="flex w-full items-center gap-1.5 text-left text-[11px] text-[#cbd5e1] hover:text-white"
                      >
                        {ver[k as 'imp' | 'look' | 'exp']
                          ? <CheckSquare className="h-3.5 w-3.5 text-[#10b981] shrink-0" />
                          : <Square className="h-3.5 w-3.5 text-[#64748b] shrink-0" />}
                        <span>{lbl}</span>
                      </button>
                    ))}
                  </div>
                  {onAddStockItem && (
                    <button
                      type="button"
                      onClick={() =>
                        onAddStockItem({
                          name: drug.name,
                          activeIngredient: drug.active_ingredient || '',
                          gtin: drug.gtin || lastBarcode?.ean13 || lastBarcode?.gtin14 || drug.ndc || '',
                          lot: lastBarcode?.lot || '',
                          expiryIso: lastBarcode?.expiryIso || '',
                        })
                      }
                      className="w-full rounded border border-[#10b981]/50 bg-[#10b981]/10 py-1.5 text-[11px] font-bold text-[#6ee7b7] hover:bg-[#10b981]/20"
                    >
                      + {isEn ? 'Track Expiry in Family Health Vault' : 'İlaç Stoğuna / SKT Takibine Ekle'}
                    </button>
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
