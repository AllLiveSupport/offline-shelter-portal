import { useEffect, useMemo, useRef, useState } from 'react';
import {
  BookOpen, CheckCircle2, Cpu, FileSearch, FolderSearch, Languages, Loader2,
  RefreshCw, ScanText, Sparkles, Trash2, X, XCircle
} from 'lucide-react';
import { useLang } from '../i18n';

export interface OcrJob {
  id: string;
  name: string;
  input_label: string;
  input_rel: string | null;
  kiwix_url: string | null;
  output_rel: string | null;
  lang: string;
  dpi: number;
  engine_requested: string;
  engine_used: string;
  status: 'queued' | 'running' | 'done' | 'cancelled' | 'error';
  phase: string;
  done_pages: number;
  total_pages: number;
  ocr_pages: number;
  skipped_pages: number;
  chars_added: number;
  progress_pct: number;
  elapsed_ms: number;
  error: string | null;
}

interface OcrStatus {
  available: boolean;
  has_ocrmypdf: boolean;
  has_pymupdf: boolean;
  default_engine: string;
  languages: string[];
  tessdata_dir: string | null;
  cpu_threads: number;
  jobs: OcrJob[];
}

interface OcrCandidate {
  path: string;
  name: string;
  category: string;
  size: number;
  pages: number;
  avg_chars: number;
  needs_ocr: boolean;
  partial_ocr: boolean;
  has_ocr_copy: boolean;
}

interface PdfOcrControlsProps {
  activeFile: string;
  activeRawUrl: string;
  pageNum: number;
  numPages: number;
  pageText: string;
  pdfLoading: boolean;
  pdfErr: string;
  isFullscreen?: boolean;
  onPageOcrText: (text: string) => void;
  onOpenPdf: (relPath: string, page?: number) => void;
  onRefreshPdfs: () => void;
}

const LANG_PRESETS: { value: string; labelTr: string; labelEn: string; req: string[] }[] = [
  { value: 'tur+eng', labelTr: '🇹🇷+🇬🇧 Türkçe + İngilizce', labelEn: '🇹🇷+🇬🇧 Turkish + English', req: ['tur', 'eng'] },
  { value: 'tur', labelTr: '🇹🇷 Türkçe', labelEn: '🇹🇷 Turkish', req: ['tur'] },
  { value: 'eng', labelTr: '🇬🇧 İngilizce', labelEn: '🇬🇧 English', req: ['eng'] },
  { value: 'deu', labelTr: '🇩🇪 Almanca', labelEn: '🇩🇪 German', req: ['deu'] },
  { value: 'deu+eng', labelTr: '🇩🇪+🇬🇧 Almanca + İngilizce', labelEn: '🇩🇪+🇬🇧 German + English', req: ['deu', 'eng'] },
  { value: 'fra', labelTr: '🇫🇷 Fransızca', labelEn: '🇫🇷 French', req: ['fra'] },
  { value: 'rus', labelTr: '🇷🇺 Rusça', labelEn: '🇷🇺 Russian', req: ['rus'] },
  { value: 'tur+deu+eng', labelTr: '🌍 TR + DE + EN', labelEn: '🌍 TR + DE + EN', req: ['tur', 'deu', 'eng'] },
];

const MODE_PRESETS = [
  { id: 'fast', labelTr: '⚡ Hızlı (150 DPI)', labelEn: '⚡ Fast (150 DPI)', dpi: 150, deskew: false },
  { id: 'balanced', labelTr: '⚖️ Dengeli (220 DPI)', labelEn: '⚖️ Balanced (220 DPI)', dpi: 220, deskew: false },
  { id: 'accurate', labelTr: '🎯 Yüksek + Eğrilik Düzelt (300 DPI)', labelEn: '🎯 High + Deskew (300 DPI)', dpi: 300, deskew: true },
] as const;

export function PdfOcrControls({
  activeFile,
  activeRawUrl,
  pageNum,
  numPages,
  pageText,
  pdfLoading,
  pdfErr,
  isFullscreen = false,
  onPageOcrText,
  onOpenPdf,
  onRefreshPdfs,
}: PdfOcrControlsProps) {
  const { lang: uiLang } = useLang();
  const isEn = uiLang === 'en';
  const [status, setStatus] = useState<OcrStatus | null>(null);
  const [lang, setLang] = useState('tur+eng');
  const [modeId, setModeId] = useState<'fast' | 'balanced' | 'accurate'>('balanced');
  const [engine, setEngine] = useState<'auto' | 'ocrmypdf' | 'pymupdf'>('auto');
  const [overwrite, setOverwrite] = useState(false);
  const [reindexRag, setReindexRag] = useState(true);
  const [pageBusy, setPageBusy] = useState(false);
  const [pageNotice, setPageNotice] = useState('');
  const [modalOpen, setModalOpen] = useState(false);
  const [candLoading, setCandLoading] = useState(false);
  const [candidates, setCandidates] = useState<OcrCandidate[]>([]);
  const [candFilter, setCandFilter] = useState<'needs' | 'partial' | 'all'>('needs');
  const [selectedPaths, setSelectedPaths] = useState<Record<string, boolean>>({});
  const completedSetRef = useRef<Set<string>>(new Set());
  const [autoStat, setAutoStat] = useState<{
    enabled: boolean;
    eco_paused: boolean;
    watch_dir: string;
    output_dir: string;
    pending_count: number;
    pending: string[];
    recent: string[];
  } | null>(null);
  const [autoBusy, setAutoBusy] = useState(false);
  const autoFileRef = useRef<HTMLInputElement | null>(null);

  const loadStatus = async () => {
    try {
      const [r, ar] = await Promise.all([
        fetch('/api/ocr/status'),
        fetch('/api/ocr/auto-status').catch(() => null),
      ]);
      if (ar && ar.ok) {
        const ad = await ar.json();
        setAutoStat(ad);
      }
      if (!r.ok) return;
      const d: OcrStatus = await r.json();
      setStatus(d);
      const justFinished = (d.jobs || []).some(
        (j) => j.status === 'done' && !completedSetRef.current.has(j.id)
      );
      for (const j of d.jobs || []) {
        if (j.status === 'done') {
          completedSetRef.current.add(j.id);
        }
      }
      if (justFinished) {
        onRefreshPdfs();
      }
    } catch {
      // ignore offline transient error
    }
  };

  useEffect(() => {
    loadStatus();
  }, []);

  const hasActiveJobs = useMemo(
    () => (status?.jobs || []).some((j) => j.status === 'queued' || j.status === 'running'),
    [status?.jobs]
  );

  useEffect(() => {
    const autoPending = (autoStat?.pending_count || 0) > 0;
    if (!hasActiveJobs && !modalOpen && !autoPending) return;
    const ms = hasActiveJobs || autoPending ? 700 : 2500;
    const iv = setInterval(loadStatus, ms);
    return () => clearInterval(iv);
  }, [hasActiveJobs, modalOpen, autoStat?.pending_count]);

  // Smart language default based on active file (user override stays sticky once changed manually)
  const [userPickedLang, setUserPickedLang] = useState(false);
  useEffect(() => {
    if (userPickedLang || !activeFile) return;
    const low = activeFile.toLowerCase();
    if (low.startsWith('/kiwix/') || low.includes('fm_3') || low.includes('where_there') || low.includes('kearny') || low.includes('survivor')) {
      setLang('eng');
    } else if (low.includes('afad') || low.includes('kizilay') || low.includes('turk')) {
      setLang('tur+eng');
    }
  }, [activeFile, userPickedLang]);

  const langOptions = useMemo(() => {
    const installed = new Set(status?.languages || ['tur', 'eng']);
    const list = LANG_PRESETS
      .filter((p) => p.req.every((x) => installed.has(x)))
      .map((p) => ({ value: p.value, label: isEn ? p.labelEn : p.labelTr }));
    for (const extra of status?.languages || []) {
      if (!list.some((p) => p.value === extra)) {
        list.push({ value: extra, label: `🌐 ${extra.toUpperCase()}` });
      }
    }
    return list.length ? list : [{ value: 'eng', label: isEn ? '🇬🇧 English' : '🇬🇧 İngilizce' }];
  }, [status?.languages, isEn]);

  const activePreset = MODE_PRESETS.find((m) => m.id === modeId) || MODE_PRESETS[1];
  const isKiwixPdf = activeFile.startsWith('/kiwix/') || activeRawUrl.startsWith('/kiwix/');
  const isScannedHint = !pdfLoading && !pdfErr && !!activeFile && numPages > 0 && pageText.trim().length < 25;

  const runPageOcr = async () => {
    if (!activeFile || pageBusy) return;
    setPageBusy(true);
    setPageNotice('');
    try {
      const payload = isKiwixPdf
        ? { kiwix_url: activeRawUrl || activeFile, page: pageNum, lang, dpi: activePreset.dpi, force: true }
        : { file: activeFile, page: pageNum, lang, dpi: activePreset.dpi, force: true };
      const r = await fetch('/api/ocr/page', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
      const d = await r.json();
      if (!d.ok) {
        setPageNotice(isEn ? `❌ OCR error: ${d.error || 'Unknown error'}` : `❌ OCR hatası: ${d.error || 'Bilinmeyen hata'}`);
      } else {
        const txt = String(d.text || '').trim();
        onPageOcrText(txt);
        setPageNotice(
          txt
            ? (isEn
                ? `✓ Scanned page ${d.page} (${txt.length} chars, ${(Number(d.elapsed_ms || 0) / 1000).toFixed(1)}s) — ready to translate.`
                : `✓ Sayfa ${d.page} tarandı (${txt.length} karakter, ${(Number(d.elapsed_ms || 0) / 1000).toFixed(1)}s) — Sağ panelde çevirebilirsiniz.`)
            : (isEn
                ? `ℹ️ Scanned page ${d.page}, no readable text found.`
                : `ℹ️ Sayfa ${d.page} tarandı ancak okunabilir metin bulunamadı.`)
        );
      }
    } catch (e: any) {
      setPageNotice(isEn ? `❌ OCR connection error: ${e?.message || e}` : `❌ OCR bağlantı hatası: ${e?.message || e}`);
    } finally {
      setPageBusy(false);
    }
  };

  const startSingleFullOcr = async () => {
    if (!activeFile) return;
    setPageNotice('');
    try {
      const item = isKiwixPdf
        ? {
            kiwix_url: activeRawUrl || activeFile,
            title: (activeFile.split('/').pop() || 'Kiwix PDF').split('?')[0],
          }
        : { file: activeFile };
      const r = await fetch('/api/ocr/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          items: [item],
          lang,
          dpi: activePreset.dpi,
          engine,
          deskew: activePreset.deskew,
          force: false,
          overwrite: isKiwixPdf ? false : overwrite,
          reindex_rag: reindexRag,
        }),
      });
      const d = await r.json();
      if (!d.ok) {
        setPageNotice(isEn ? `❌ Failed to start: ${d.error || 'Error'}` : `❌ Başlatılamadı: ${d.error || 'Hata'}`);
      } else {
        await loadStatus();
      }
    } catch (e: any) {
      setPageNotice(isEn ? `❌ Failed to start: ${e?.message || e}` : `❌ Başlatma hatası: ${e?.message || e}`);
    }
  };

  const loadCandidates = async (forceRefresh = false) => {
    setCandLoading(true);
    try {
      const r = await fetch(`/api/ocr/candidates${forceRefresh ? '?refresh=1' : ''}`);
      const d = await r.json();
      if (d.ok && Array.isArray(d.items)) {
        setCandidates(d.items);
        const initSel: Record<string, boolean> = {};
        for (const it of d.items as OcrCandidate[]) {
          if (it.needs_ocr && !it.has_ocr_copy) {
            initSel[it.path] = true;
          }
        }
        setSelectedPaths(initSel);
      }
    } finally {
      setCandLoading(false);
    }
  };

  const uploadAutoOcrFiles = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files || []);
    if (!files.length || autoBusy) return;
    setAutoBusy(true);
    setPageNotice('');
    try {
      let okCount = 0;
      for (const f of files) {
        const res = await fetch(
          `/api/ocr/auto-upload?filename=${encodeURIComponent(f.name)}`,
          {
            method: 'POST',
            headers: { 'Content-Type': 'application/octet-stream' },
            body: f,
          }
        );
        const body = await res.json().catch(() => ({}));
        if (res.ok && body.ok) {
          okCount += 1;
        } else {
          setPageNotice(body.error || (isEn ? 'Auto-OCR upload failed' : 'Otomatik OCR yüklemesi başarısız'));
        }
      }
      if (okCount > 0) {
        setPageNotice(
          isEn
            ? `Queued ${okCount} file(s) in _OTOMATIK_OCR (auto OCR + RAG <15s)`
            : `${okCount} dosya _OTOMATIK_OCR klasörüne bırakıldı (otomatik OCR + RAG)`
        );
      }
      await loadStatus();
    } catch {
      setPageNotice(isEn ? 'Auto-OCR upload error' : 'Otomatik OCR yükleme hatası');
    } finally {
      setAutoBusy(false);
      if (autoFileRef.current) {
        autoFileRef.current.value = '';
      }
    }
  };

  const openBatchModal = () => {
    setModalOpen(true);
    if (candidates.length === 0) {
      loadCandidates(false);
    }
  };

  const startBatchOcr = async () => {
    const picked = Object.entries(selectedPaths)
      .filter(([, v]) => v)
      .map(([path]) => ({ file: path }));
    if (!picked.length) return;
    await fetch('/api/ocr/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: picked,
        lang,
        dpi: activePreset.dpi,
        engine,
        deskew: activePreset.deskew,
        force: false,
        overwrite,
        reindex_rag: reindexRag,
      }),
    });
    await loadStatus();
  };

  const cancelJob = async (id: string) => {
    await fetch('/api/ocr/cancel', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    await loadStatus();
  };

  const clearJobs = async () => {
    await fetch('/api/ocr/clear', { method: 'POST' });
    await loadStatus();
  };

  const filteredCandidates = useMemo(() => {
    if (candFilter === 'needs') return candidates.filter((c) => c.needs_ocr);
    if (candFilter === 'partial') return candidates.filter((c) => c.partial_ocr);
    return candidates;
  }, [candidates, candFilter]);

  const selectedCount = useMemo(
    () => Object.values(selectedPaths).filter(Boolean).length,
    [selectedPaths]
  );

  const visibleJobs = (status?.jobs || []).slice(-4).reverse();

  return (
    <div className="w-full space-y-2 mb-3">
      {/* Compact OCR Control Bar */}
      {!isFullscreen && (
        <div className="rounded-lg border border-[#1e293b] bg-[#0f172a] px-2.5 py-2 flex flex-wrap items-center gap-2 text-xs">
          <div className="flex items-center gap-1.5 font-semibold text-[#7bd0ff]">
            <ScanText className="h-3.5 w-3.5 text-[#f59e0b]" />
            <span>OCR</span>
            {status && (
              <span
                className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[10px] font-mono text-[#94a3b8]"
                title={isEn ? 'Active multi-core OCR engine' : 'Aktif çok çekirdekli OCR motoru'}
              >
                {status.has_ocrmypdf && engine !== 'pymupdf'
                  ? `ocrmypdf • ${status.cpu_threads}T`
                  : `PyMuPDF • ${status.cpu_threads}T`}
              </span>
            )}
          </div>

          {/* Language Selector */}
          <label className="flex items-center gap-1 text-[11px] text-[#94a3b8]">
            <Languages className="h-3 w-3 text-[#7bd0ff]" />
            <select
              value={lang}
              onChange={(e) => {
                setUserPickedLang(true);
                setLang(e.target.value);
              }}
              className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[11px] text-[#e2e8f0]"
              title="OCR Tarama Dili"
            >
              {langOptions.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
          </label>

          {/* Quality / Speed Preset */}
          <select
            value={modeId}
            onChange={(e) => setModeId(e.target.value as any)}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[11px] text-[#cbd5e1]"
            title={isEn ? 'Speed & Accuracy Mode' : 'Hız ve Doğruluk Modu'}
          >
            {MODE_PRESETS.map((m) => (
              <option key={m.id} value={m.id}>
                {isEn ? m.labelEn : m.labelTr}
              </option>
            ))}
          </select>

          {/* Engine Selector (shown cleanly on Linux/Windows) */}
          <select
            value={engine}
            onChange={(e) => setEngine(e.target.value as any)}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[11px] text-[#94a3b8]"
            title={isEn ? 'OCR Engine' : 'OCR Motoru'}
          >
            <option value="auto">
              {isEn ? 'Engine: Auto' : 'Motor: Otomatik'} ({status?.has_ocrmypdf ? 'ocrmypdf' : 'PyMuPDF'})
            </option>
            {status?.has_ocrmypdf && <option value="ocrmypdf">{isEn ? 'ocrmypdf (Native Fast)' : 'ocrmypdf (Doğal Hızlı)'}</option>}
            <option value="pymupdf">{isEn ? 'PyMuPDF+Tesseract (Multi-Core)' : 'PyMuPDF+Tesseract (Çok Çekirdek)'}</option>
          </select>

          <button
            onClick={runPageOcr}
            disabled={!status?.available || !activeFile || pageBusy}
            className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-[11px] font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/25 disabled:opacity-40"
            title={isEn ? 'Run OCR on current page immediately' : 'Aktif sayfayı anında OCR tarayıp metin ve çeviri paneline aktar'}
          >
            {pageBusy ? (
              <>
                <Loader2 className="inline h-3 w-3 mr-1 animate-spin" />
                {isEn ? 'Scanning...' : 'Taranıyor...'}
              </>
            ) : (
              <>
                <FileSearch className="inline h-3 w-3 mr-1" />
                {isEn ? 'Scan Page' : 'Sayfayı Tara'}
              </>
            )}
          </button>

          <button
            onClick={startSingleFullOcr}
            disabled={!status?.available || !activeFile}
            className="rounded bg-[#f59e0b] px-2.5 py-1 text-[11px] font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-40"
            title={
              isKiwixPdf
                ? (isEn ? 'Save searchable OCR PDF into 09_OZEL_ARSIV/OCR_PDFLER/' : "Bu Kiwix PDF'yi OCR ile 09_OZEL_ARSIV/OCR_PDFLER/ içine aranabilir PDF olarak kaydet")
                : (isEn ? 'Convert entire PDF to searchable PDF with multi-core OCR' : 'Tüm PDF sayfalarını çok çekirdekli OCR ile aranabilir PDF yap')
            }
          >
            <Sparkles className="inline h-3 w-3 mr-1" />
            {isKiwixPdf ? (isEn ? 'Save Searchable PDF' : 'PDF’yi Aranabilir Kaydet') : (isEn ? 'OCR Entire PDF' : 'PDF’yi OCR Yap')}
          </button>

          <div className="ml-auto flex items-center gap-1.5">
            <input
              ref={autoFileRef}
              type="file"
              multiple
              accept=".pdf,.png,.jpg,.jpeg,.bmp,.webp,.tif,.tiff"
              onChange={uploadAutoOcrFiles}
              className="hidden"
            />
            <button
              type="button"
              disabled={autoBusy}
              onClick={() => autoFileRef.current?.click()}
              className="rounded border border-[#334155] bg-[#0f172a] px-2.5 py-1 text-[11px] font-semibold text-[#6ee7b7] hover:border-[#10b981]/60 disabled:opacity-50"
              title={
                isEn
                  ? `Drop image/PDF into ${autoStat?.watch_dir || '_OTOMATIK_OCR'} for auto background OCR & RAG`
                  : `${autoStat?.watch_dir || '03_PDF_KITAP_KUTUPHANESI/_OTOMATIK_OCR'} klasörüne tarama/fotoğraf bırak (Otomatik OCR + RAG)`
              }
            >
              {autoBusy
                ? (isEn ? 'Uploading...' : 'Yükleniyor...')
                : (isEn ? 'Auto-OCR Drop' : '_OTOMATIK_OCR Yükle')}
              {autoStat && autoStat.pending_count > 0 ? ` (${autoStat.pending_count})` : ''}
            </button>

            <button
              onClick={openBatchModal}
              className="rounded border border-[#334155] bg-[#1e293b] px-2.5 py-1 text-[11px] font-semibold text-[#e2e8f0] hover:border-[#f59e0b]/60"
              title={isEn ? 'Find scanned PDFs across library and batch OCR' : 'Kütüphanedeki taranmış (metinsiz) PDF dosyalarını tespit et ve toplu OCR çalıştır'}
            >
              <FolderSearch className="inline h-3.5 w-3.5 mr-1 text-[#ffc174]" />
              {isEn ? 'Batch OCR Finder' : 'Toplu OCR Bul'}
            </button>
          </div>
        </div>
      )}

      {/* Missing Tessdata Alert */}
      {status && !status.available && (
        <div className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-3 py-2 text-xs text-[#ffd599]">
          {isEn
            ? <>⚠️ OCR engine or language pack (.traineddata / PyMuPDF) not ready yet. Check the top auto-repair banner or install <b>OCR Language Pack</b> &amp; <b>Portable Python+OCR</b> in Setup.</>
            : <>⚠️ OCR motoru veya dil verisi (.traineddata / PyMuPDF) henüz hazır değil. Üst uyarıdan veya <b>Kurulum &amp; İndirme</b> sekmesinden <b>OCR Dil Paketi</b> &amp; <b>Taşınabilir Python</b> kurulumunu tamamlayın.</>}
        </div>
      )}

      {/* Smart Scanned Page Banner */}
      {status?.available && isScannedHint && !pageNotice && (
        <div className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-3 py-2 text-xs text-[#fde68a] flex flex-wrap items-center justify-between gap-2">
          <span>
            {isEn
              ? <>📷 <b>Scanned page detected</b> (no embedded text layer) — run OCR to copy &amp; translate.</>
              : <>📷 <b>Taranmış sayfa algılandı</b> (gömülü metin katmanı yok) — çeviri ve kopyalama için OCR tarayabilirsiniz.</>}
          </span>
          <div className="flex items-center gap-2">
            <button
              onClick={runPageOcr}
              disabled={pageBusy}
              className="rounded bg-[#38bdf8]/20 border border-[#38bdf8]/40 px-2 py-1 text-[11px] font-bold text-[#7bd0ff]"
            >
              {isEn ? 'Scan This Page' : 'Bu Sayfayı OCR Tara'}
            </button>
            <button
              onClick={startSingleFullOcr}
              className="rounded bg-[#f59e0b] px-2 py-1 text-[11px] font-bold text-[#0b1120]"
            >
              {isEn ? 'OCR Full PDF' : 'Tüm PDF’yi OCR Yap'}
            </button>
          </div>
        </div>
      )}

      {/* Page OCR Notice */}
      {pageNotice && (
        <div className="rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-[11px] text-[#bae6fd] flex items-center justify-between">
          <span>{pageNotice}</span>
          <button onClick={() => setPageNotice('')} className="text-[#64748b] hover:text-white ml-2">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Live Jobs Queue Strip */}
      {visibleJobs.length > 0 && (
        <div className="rounded-lg border border-[#334155] bg-[#0b1120]/90 p-2.5 space-y-2">
          <div className="flex items-center justify-between text-[11px] font-bold text-[#94a3b8]">
            <span>
              <Cpu className="inline h-3.5 w-3.5 mr-1 text-[#f59e0b]" />
              {isEn ? `OCR Job Queue (${visibleJobs.length})` : `OCR İşlem Kuyruğu (${visibleJobs.length})`}
            </span>
            {!hasActiveJobs && (
              <button onClick={clearJobs} className="text-[#94a3b8] hover:text-white flex items-center gap-1">
                <Trash2 className="h-3 w-3" /> Temizle
              </button>
            )}
          </div>
          {visibleJobs.map((j) => (
            <div key={j.id} className="rounded border border-[#1e293b] bg-[#111827] px-2.5 py-2 text-[11px] space-y-1">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-[#f8fafc] truncate max-w-[340px]" title={j.name}>
                  {j.status === 'done' && <CheckCircle2 className="inline h-3.5 w-3.5 mr-1 text-[#4ade80]" />}
                  {(j.status === 'running' || j.status === 'queued') && (
                    <Loader2 className="inline h-3.5 w-3.5 mr-1 animate-spin text-[#38bdf8]" />
                  )}
                  {(j.status === 'error' || j.status === 'cancelled') && (
                    <XCircle className="inline h-3.5 w-3.5 mr-1 text-[#f87171]" />
                  )}
                  {j.name}
                </span>
                <div className="flex items-center gap-2 text-[10px] font-mono text-[#94a3b8]">
                  <span className="rounded bg-[#0b1120] px-1.5 py-0.5 text-[#7bd0ff]">
                    {j.engine_used} • {j.lang}
                  </span>
                  {j.total_pages > 0 && (
                    <span>
                      {j.done_pages}/{j.total_pages} syf
                    </span>
                  )}
                  {j.chars_added > 0 && <span>+{j.chars_added.toLocaleString()} krk</span>}
                  <span>%{Math.round(j.progress_pct)}</span>
                  {(j.status === 'running' || j.status === 'queued') && (
                    <button
                      onClick={() => cancelJob(j.id)}
                      className="rounded border border-[#ef4444]/40 bg-[#ef4444]/15 px-1.5 py-0.5 text-[#fca5a5] hover:bg-[#ef4444]/30"
                    >
                      {isEn ? 'Cancel' : 'İptal'}
                    </button>
                  )}
                  {j.status === 'done' && j.output_rel && (
                    <button
                      onClick={() => onOpenPdf(j.output_rel!, 1)}
                      className="rounded bg-[#10b981]/20 border border-[#10b981]/50 px-2 py-0.5 font-sans font-bold text-[#6ee7b7] hover:bg-[#10b981]/30"
                    >
                      <BookOpen className="inline h-3 w-3 mr-1" />
                      {isEn ? 'Open OCR PDF →' : 'OCR PDF Aç →'}
                    </button>
                  )}
                </div>
              </div>
              <div className="h-1.5 w-full rounded bg-[#1e293b] overflow-hidden">
                <div
                  className={`h-full transition-all duration-300 ${
                    j.status === 'done'
                      ? 'bg-[#10b981]'
                      : j.status === 'error' || j.status === 'cancelled'
                      ? 'bg-[#ef4444]'
                      : 'bg-[#f59e0b]'
                  }`}
                  style={{ width: `${Math.max(4, Math.min(100, j.progress_pct))}%` }}
                />
              </div>
              <div className="text-[10px] text-[#94a3b8] flex justify-between">
                <span>{j.error ? `Hata: ${j.error}` : j.phase}</span>
                {j.output_rel && j.status === 'done' && (
                  <span className="font-mono text-[#64748b] truncate max-w-[260px]">{j.output_rel}</span>
                )}
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Batch OCR Scanner Modal */}
      {modalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4">
          <div className="w-full max-w-4xl max-h-[88vh] rounded-xl border border-[#334155] bg-[#0f172a] shadow-2xl flex flex-col overflow-hidden">
            <div className="flex items-center justify-between border-b border-[#1e293b] px-4 py-3 bg-[#111827]">
              <div>
                <h3 className="text-sm font-bold text-[#f8fafc] flex items-center gap-2">
                  <ScanText className="h-4 w-4 text-[#f59e0b]" />
                  {isEn ? 'Find Scanned PDFs & Batch OCR (Linux + Windows Multi-Core)' : 'Taranmış PDF Bul & Toplu OCR (Linux + Windows Çok Çekirdek)'}
                </h3>
                <p className="text-[11px] text-[#94a3b8]">
                  {isEn
                    ? 'Automatically detects scanned PDFs lacking text layers and converts them into searchable PDFs.'
                    : 'Metin katmanı olmayan kitapları otomatik tespit eder; var olan metin sayfalarını atlayıp hızlıca aranabilir hale getirir.'}
                </p>
              </div>
              <button onClick={() => setModalOpen(false)} className="rounded p-1 text-[#94a3b8] hover:text-white">
                <X className="h-5 w-5" />
              </button>
            </div>

            {/* Settings Row */}
            <div className="border-b border-[#1e293b] bg-[#0b1120] px-4 py-2.5 flex flex-wrap items-center gap-3 text-xs">
              <div className="flex items-center gap-1.5">
                <span className="text-[#94a3b8]">Dil:</span>
                <select
                  value={lang}
                  onChange={(e) => {
                    setUserPickedLang(true);
                    setLang(e.target.value);
                  }}
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-xs text-white"
                >
                  {langOptions.map((o) => (
                    <option key={o.value} value={o.value}>
                      {o.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex items-center gap-1.5">
                <span className="text-[#94a3b8]">{isEn ? 'Quality:' : 'Kalite:'}</span>
                <select
                  value={modeId}
                  onChange={(e) => setModeId(e.target.value as any)}
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-xs text-white"
                >
                  {MODE_PRESETS.map((m) => (
                    <option key={m.id} value={m.id}>
                      {isEn ? m.labelEn : m.labelTr}
                    </option>
                  ))}
                </select>
              </div>
              <label className="flex items-center gap-1.5 text-[11px] text-[#cbd5e1] cursor-pointer">
                <input
                  type="checkbox"
                  checked={overwrite}
                  onChange={(e) => setOverwrite(e.target.checked)}
                />
                {isEn ? 'Overwrite original (otherwise saves _OCR.pdf copy)' : 'Orijinalin üzerine yaz (kapalıysa _OCR.pdf kopyası)'}
              </label>
              <label className="flex items-center gap-1.5 text-[11px] text-[#cbd5e1] cursor-pointer">
                <input
                  type="checkbox"
                  checked={reindexRag}
                  onChange={(e) => setReindexRag(e.target.checked)}
                />
                {isEn ? 'Reindex RAG database' : 'RAG indeksini güncelle'}
              </label>
              <button
                onClick={() => loadCandidates(true)}
                disabled={candLoading}
                className="ml-auto rounded border border-[#334155] bg-[#1e293b] px-2.5 py-1 text-[11px] text-[#7bd0ff]"
              >
                <RefreshCw className={`inline h-3 w-3 mr-1 ${candLoading ? 'animate-spin' : ''}`} />
                {isEn ? 'Rescan Disk' : 'Diski Yeniden Tara'}
              </button>
            </div>

            {/* Filter Tabs */}
            <div className="flex items-center gap-2 border-b border-[#1e293b] px-4 py-2 text-xs">
              <button
                onClick={() => setCandFilter('needs')}
                className={`rounded px-2.5 py-1 font-semibold ${
                  candFilter === 'needs' ? 'bg-[#f59e0b] text-[#0b1120]' : 'bg-[#1e293b] text-[#cbd5e1]'
                }`}
              >
                {isEn ? `🔴 Needs OCR (${candidates.filter((c) => c.needs_ocr).length})` : `🔴 OCR Gereken (${candidates.filter((c) => c.needs_ocr).length})`}
              </button>
              <button
                onClick={() => setCandFilter('partial')}
                className={`rounded px-2.5 py-1 font-semibold ${
                  candFilter === 'partial' ? 'bg-[#f59e0b] text-[#0b1120]' : 'bg-[#1e293b] text-[#cbd5e1]'
                }`}
              >
                {isEn ? `🟡 Partial Text (${candidates.filter((c) => c.partial_ocr).length})` : `🟡 Kısmi Metin (${candidates.filter((c) => c.partial_ocr).length})`}
              </button>
              <button
                onClick={() => setCandFilter('all')}
                className={`rounded px-2.5 py-1 font-semibold ${
                  candFilter === 'all' ? 'bg-[#f59e0b] text-[#0b1120]' : 'bg-[#1e293b] text-[#cbd5e1]'
                }`}
              >
                {isEn ? `📁 All PDFs (${candidates.length})` : `📁 Tüm PDF’ler (${candidates.length})`}
              </button>
              <button
                onClick={() => {
                  const next: Record<string, boolean> = { ...selectedPaths };
                  const allOn = filteredCandidates.every((c) => next[c.path]);
                  for (const c of filteredCandidates) {
                    next[c.path] = !allOn;
                  }
                  setSelectedPaths(next);
                }}
                className="ml-auto text-[11px] text-[#7bd0ff] hover:underline"
              >
                {isEn ? 'Toggle Select All' : 'Listeyi Tümünü Seç / Kaldır'}
              </button>
            </div>

            {/* Candidates List */}
            <div className="flex-1 overflow-y-auto p-3 space-y-1.5">
              {candLoading && (
                <div className="py-12 text-center text-xs text-[#94a3b8]">
                  <Loader2 className="inline h-5 w-5 animate-spin mr-2 text-[#f59e0b]" />
                  {isEn ? 'Scanning PDF library and analyzing embedded text layers...' : 'PDF kütüphanesi taranıyor ve gömülü metin katmanları analiz ediliyor...'}
                </div>
              )}
              {!candLoading && filteredCandidates.length === 0 && (
                <div className="py-10 text-center text-xs text-[#94a3b8]">
                  {isEn ? 'No PDFs match this filter — all PDFs may already have searchable text!' : 'Bu filtrede PDF bulunamadı. Harika — tüm PDF’ler zaten aranabilir metin içeriyor olabilir!'}
                </div>
              )}
              {!candLoading &&
                filteredCandidates.map((c) => (
                  <label
                    key={c.path}
                    className="flex items-center gap-3 rounded border border-[#1e293b] bg-[#111827] px-3 py-2 text-xs cursor-pointer hover:border-[#334155]"
                  >
                    <input
                      type="checkbox"
                      checked={!!selectedPaths[c.path]}
                      onChange={(e) =>
                        setSelectedPaths((prev) => ({ ...prev, [c.path]: e.target.checked }))
                      }
                    />
                    <div className="min-w-0 flex-1">
                      <div className="font-semibold text-[#f8fafc] truncate">{c.name}</div>
                      <div className="text-[10px] text-[#94a3b8] truncate">
                        {c.category} • {c.pages} {isEn ? 'pages' : 'sayfa'} • {(c.size / 1048576).toFixed(1)} MB
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0 text-[10px] font-mono">
                      {c.has_ocr_copy && (
                        <span className="rounded bg-[#10b981]/20 border border-[#10b981]/40 px-1.5 py-0.5 text-[#6ee7b7]">
                          _OCR.pdf ✓
                        </span>
                      )}
                      <span
                        className={`rounded px-1.5 py-0.5 ${
                          c.needs_ocr
                            ? 'bg-[#ef4444]/20 text-[#fca5a5]'
                            : c.partial_ocr
                            ? 'bg-[#f59e0b]/20 text-[#fde68a]'
                            : 'bg-[#10b981]/15 text-[#6ee7b7]'
                        }`}
                      >
                        ~{c.avg_chars} krk/syf
                      </span>
                    </div>
                  </label>
                ))}
            </div>

            {/* Footer */}
            <div className="border-t border-[#1e293b] bg-[#111827] px-4 py-3 flex items-center justify-between gap-3">
              <span className="text-xs text-[#94a3b8]">
                {isEn ? 'Selected:' : 'Seçilen:'} <b className="text-white">{selectedCount}</b> PDF
              </span>
              <div className="flex items-center gap-2">
                <button
                  onClick={() => setModalOpen(false)}
                  className="rounded border border-[#334155] px-3 py-1.5 text-xs text-[#cbd5e1]"
                >
                  {isEn ? 'Close' : 'Kapat'}
                </button>
                <button
                  onClick={startBatchOcr}
                  disabled={selectedCount === 0}
                  className="rounded bg-[#f59e0b] px-4 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-40"
                >
                  <Sparkles className="inline h-3.5 w-3.5 mr-1" />
                  {isEn ? `Start Batch OCR (${selectedCount})` : `Seçilenleri OCR Başlat (${selectedCount})`}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

