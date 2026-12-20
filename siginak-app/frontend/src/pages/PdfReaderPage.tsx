import { useEffect, useRef, useState } from 'react';
import * as pdfjsLib from 'pdfjs-dist';
import { PdfOcrControls } from '../components/PdfOcrControls';
import { useLang } from '../i18n';
import { translateTextChunked } from '../utils/chunkTranslate';
import {
  BookOpen, Bot, ChevronLeft, ChevronRight, Copy, FileText, Languages,
  ListTree, Maximize2, Minimize2, Moon, PanelLeftClose, PanelLeftOpen,
  PanelRightClose, PanelRightOpen, RotateCw, Search, Square, Sun, ZoomIn, ZoomOut
} from 'lucide-react';

pdfjsLib.GlobalWorkerOptions.workerSrc = '/pdf.worker.min.mjs';

interface PdfItem {
  path: string;
  name: string;
  category: string;
  size: number;
}

export function PdfReaderPage({
  initialTarget,
  usbRoot,
  pdfCount = 0,
  visible: isPageVisible = true,
  onAskAi,
}: {
  initialTarget?: { file: string; page: number } | null;
  usbRoot?: string;
  pdfCount?: number;
  visible?: boolean;
  onAskAi: (prompt: string) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [pdfs, setPdfs] = useState<PdfItem[]>([]);
  const [catFilter, setCatFilter] = useState('ALL');
  const [q, setQ] = useState('');
  const [activeFile, setActiveFile] = useState('');
  const [pdfDoc, setPdfDoc] = useState<any>(null);
  const [pageNum, setPageNum] = useState(1);
  const [pageInput, setPageInput] = useState('1');
  const [numPages, setNumPages] = useState(0);
  const [scale, setScale] = useState(1.25);
  const [rotation, setRotation] = useState(0);
  const [nightMode, setNightMode] = useState(false);
  const [isFs, setIsFs] = useState(false);
  const [showLeft, setShowLeft] = useState(true);
  const [showRight, setShowRight] = useState(true);
  const [pageText, setPageText] = useState('');
  const [translated, setTranslated] = useState('');
  const [pdfErr, setPdfErr] = useState('');
  const [pdfLoading, setPdfLoading] = useState(false);
  const [loadPct, setLoadPct] = useState(0);
  const [activeRawUrl, setActiveRawUrl] = useState('');
  const [trBusy, setTrBusy] = useState(false);
  const [trProg, setTrProg] = useState('');
  const [trDir, setTrDir] = useState<'en_tr' | 'tr_en' | 'auto_tr'>('auto_tr');
  const trAbortRef = useRef<AbortController | null>(null);
  const [copied, setCopied] = useState(false);
  const [leftTab, setLeftTab] = useState<'files' | 'outline'>('files');
  const [outline, setOutline] = useState<{ title: string; page: number; level: number }[]>([]);
  const [findOpen, setFindOpen] = useState(false);
  const [findQ, setFindQ] = useState('');
  const [findHits, setFindHits] = useState<number[]>([]);
  const [findBusy, setFindBusy] = useState(false);
  const findAbortRef = useRef(0);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const textLayerRef = useRef<HTMLDivElement>(null);
  const viewportBoxRef = useRef<HTMLDivElement>(null);
  const renderTaskRef = useRef<any>(null);
  const loadingTaskRef = useRef<any>(null);
  const openSeqRef = useRef(0);
  const activeFileRef = useRef('');
  const initialTargetRef = useRef(initialTarget);
  initialTargetRef.current = initialTarget;

  useEffect(() => {
    if (!isPageVisible) return;
    const onK = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        setFindOpen(true);
        return;
      }
      if (e.key === 'Escape') {
        setIsFs(false);
        setFindOpen(false);
        return;
      }
      const el = document.activeElement as HTMLElement | null;
      const tag = el?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el?.isContentEditable) return;
      if (e.key === 'ArrowRight') {
        setPageNum((p) => (numPages ? Math.min(numPages, p + 1) : p));
      } else if (e.key === 'ArrowLeft') {
        setPageNum((p) => Math.max(1, p - 1));
      }
    };
    window.addEventListener('keydown', onK);
    return () => window.removeEventListener('keydown', onK);
  }, [numPages, isPageVisible]);

  const loadPdfs = (autoOpenFirst = false) => {
    fetch('/api/rag/pdfs')
      .then((r) => r.json())
      .then((j) => {
        const list: PdfItem[] = Array.isArray(j?.pdfs) ? j.pdfs : [];
        setPdfs(list);
        const curStillExists = list.some((it) => it.path === activeFileRef.current);
        if (activeFileRef.current && !curStillExists) {
          activeFileRef.current = '';
        }
        if (autoOpenFirst && !activeFileRef.current && list.length && !initialTargetRef.current?.file) {
          openPdf(list[0].path, 1);
        }
      })
      .catch(() => {});
  };

  useEffect(() => {
    loadPdfs(true);
    const onRef = () => {
      loadPdfs(true);
      setTimeout(() => loadPdfs(true), 1200);
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, []);

  useEffect(() => {
    // Reload PDF library cleanly whenever USB root changes
    activeFileRef.current = '';
    setPdfs([]);
    loadPdfs(true);
  }, [usbRoot]);

  useEffect(() => {
    if (pdfCount > 0 || (isPageVisible && pdfs.length === 0)) {
      loadPdfs(!activeFileRef.current && !initialTargetRef.current?.file);
    }
  }, [pdfCount, isPageVisible]);

  useEffect(() => {
    if (initialTarget?.file) {
      openPdf(initialTarget.file, initialTarget.page || 1);
    }
  }, [initialTarget]);

  useEffect(() => {
    setPageInput(String(pageNum));
  }, [pageNum]);

  const openPdf = async (rel: string, startPage = 1) => {
    const cleanTarget = rel.trim().replace(/\\/g, '/');
    if (!cleanTarget) return;
    activeFileRef.current = cleanTarget;
    const seq = ++openSeqRef.current;
    try { renderTaskRef.current?.cancel?.(); } catch {}
    try { await loadingTaskRef.current?.destroy?.(); } catch {}
    setActiveFile(cleanTarget);
    setTranslated('');
    setPageText('');
    setPdfErr('');
    setPdfLoading(true);
    setLoadPct(0);
    setRotation(0);

    const isKiwix = cleanTarget.startsWith('/kiwix/');
    const rawUrl = isKiwix
      ? `${cleanTarget}${cleanTarget.includes('?') ? '&' : '?'}__raw=1`
      : (cleanTarget.startsWith('/local-media/') || cleanTarget.startsWith('/api/pdf') || cleanTarget.startsWith('http'))
        ? cleanTarget
        : `/api/pdf?file=${encodeURIComponent(cleanTarget)}`;
    setActiveRawUrl(rawUrl);

    try {
      const loadingTask = pdfjsLib.getDocument({
        url: rawUrl,
        rangeChunkSize: 524288,
        disableAutoFetch: false,
        disableRange: isKiwix,
      });
      loadingTaskRef.current = loadingTask;
      loadingTask.onProgress = ({ loaded, total }: { loaded: number; total: number }) => {
        if (seq === openSeqRef.current && total > 0) {
          setLoadPct(Math.min(100, Math.round((loaded / total) * 100)));
        }
      };
      const doc = await loadingTask.promise;
      if (seq !== openSeqRef.current) {
        try { await doc.destroy(); } catch {}
        return;
      }
      setPdfDoc((prev: any) => {
        try { if (prev && prev !== doc) prev.destroy?.(); } catch {}
        return doc;
      });
      setNumPages(doc.numPages);
      setPageNum(Math.min(Math.max(1, startPage), doc.numPages));
      setFindHits([]);
      setOutline([]);
      doc.getOutline().then(async (raw: any[]) => {
        if (!Array.isArray(raw) || seq !== openSeqRef.current) return;
        const flat: { title: string; page: number; level: number }[] = [];
        const walk = async (items: any[], lvl: number) => {
          for (const it of items) {
            if (flat.length >= 250 || seq !== openSeqRef.current) return;
            let pg = 1;
            try {
              const dest = typeof it.dest === 'string' ? await doc.getDestination(it.dest) : it.dest;
              if (Array.isArray(dest) && dest[0]) {
                const idx = await doc.getPageIndex(dest[0]);
                pg = idx + 1;
              }
            } catch {}
            if (it.title) flat.push({ title: String(it.title), page: pg, level: lvl });
            if (Array.isArray(it.items) && it.items.length) await walk(it.items, lvl + 1);
          }
        };
        await walk(raw, 0);
        if (seq === openSeqRef.current) setOutline(flat);
      }).catch(() => {});
    } catch (e: any) {
      if (seq === openSeqRef.current) {
        setPdfErr(String(e?.message || e || (isEn ? 'Could not load PDF' : 'PDF yüklenemedi')));
      }
    } finally {
      if (seq === openSeqRef.current) {
        setPdfLoading(false);
      }
    }
  };

  useEffect(() => {
    if (!pdfDoc || !canvasRef.current) return;
    let cancelled = false;
    (async () => {
      try {
        if (renderTaskRef.current) {
          try { renderTaskRef.current.cancel(); } catch {}
        }
        const page = await pdfDoc.getPage(pageNum);
        if (cancelled) return;
        const vp = page.getViewport({ scale, rotation });
        const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
        const canvas = canvasRef.current!;
        const ctx = canvas.getContext('2d')!;
        canvas.width = Math.floor(vp.width * dpr);
        canvas.height = Math.floor(vp.height * dpr);
        canvas.style.width = `${Math.floor(vp.width)}px`;
        canvas.style.height = `${Math.floor(vp.height)}px`;
        const rt = page.render({
          canvasContext: ctx,
          viewport: vp,
          transform: dpr !== 1 ? [dpr, 0, 0, dpr, 0, 0] : undefined,
        });
        renderTaskRef.current = rt;
        await rt.promise;
        const tc = await page.getTextContent();
        if (!cancelled && textLayerRef.current) {
          const tlEl = textLayerRef.current;
          tlEl.innerHTML = '';
          tlEl.style.width = `${vp.width}px`;
          tlEl.style.height = `${vp.height}px`;
          tlEl.style.setProperty('--scale-factor', String(scale));
          try {
            const tl = new pdfjsLib.TextLayer({
              textContentSource: tc,
              container: tlEl,
              viewport: vp,
            });
            await tl.render();
          } catch {}
        }
        const txt = tc.items.map((it: any) => it.str).join(' ');
        if (!cancelled) setPageText(txt);
      } catch (e: any) {
        if (e?.name !== 'RenderingCancelledException' && !cancelled) {
          setPdfErr(String(e?.message || e));
        }
      }
    })();
    return () => { cancelled = true; };
  }, [pdfDoc, pageNum, scale, rotation]);

  const fitWidth = async () => {
    if (!pdfDoc || !viewportBoxRef.current) return;
    const page = await pdfDoc.getPage(pageNum);
    const vp0 = page.getViewport({ scale: 1, rotation });
    const avail = Math.max(320, viewportBoxRef.current.clientWidth - 40);
    setScale(Math.max(0.5, Math.min(2.8, Number((avail / vp0.width).toFixed(2)))));
  };

  const jumpToPage = () => {
    const n = parseInt(pageInput, 10);
    if (!isNaN(n) && numPages > 0) {
      setPageNum(Math.min(numPages, Math.max(1, n)));
    }
  };

  const translateTextList = async (pagesToTranslate: { num: number; text: string }[]) => {
    const cleanPages = pagesToTranslate.filter((p) => p.text.trim().length > 0);
    if (cleanPages.length === 0) return;
    try { trAbortRef.current?.abort(); } catch {}
    const ac = new AbortController();
    trAbortRef.current = ac;
    setTrBusy(true);
    setTrProg('');
    setTranslated(isEn ? 'Translating via Argos CTranslate2...' : 'Argos CTranslate2 çeviriyor...');
    const [srcL, tgtL] = trDir === 'en_tr' ? ['en', 'tr'] : trDir === 'tr_en' ? ['tr', 'en'] : ['auto', isEn ? 'en' : 'tr'];
    try {
      const donePages: string[] = [];
      for (let i = 0; i < cleanPages.length; i++) {
        if (ac.signal.aborted) return;
        const item = cleanPages[i];
        const prefix = cleanPages.length > 1 ? `--- ${isEn ? 'Page' : 'Sayfa'} ${item.num} ---\n` : '';
        const res = await translateTextChunked({
          text: item.text,
          source: srcL,
          target: tgtL,
          maxChunkChars: 2400,
          signal: ac.signal,
          onProgress: (p) => {
            if (ac.signal.aborted) return;
            const head = donePages.length > 0 ? `${donePages.join('\n\n')}\n\n` : '';
            setTranslated(`${head}${prefix}${p.translatedSoFar}`);
            const stepLbl = cleanPages.length > 1
              ? `${isEn ? 'Page' : 'Sayfa'} ${i + 1}/${cleanPages.length}${p.totalChunks > 1 ? ` • ${p.doneChunks}/${p.totalChunks}` : ''}`
              : (p.totalChunks > 1 ? `${p.doneChunks}/${p.totalChunks}` : '');
            setTrProg(stepLbl);
          },
        });
        donePages.push(`${prefix}${res.translatedText || ''}`);
      }
      if (!ac.signal.aborted) {
        setTranslated(donePages.join('\n\n'));
      }
    } catch (e: any) {
      if (e?.name === 'AbortError') return;
      const msg = String(e?.message || e || '');
      if (msg.includes('HTTP') || msg.includes('paket') || msg.includes('Model')) {
        setTranslated(
          isEn
            ? `Translation error: ${msg || 'Argos server not running yet. Check Setup / Missing Engines.'}`
            : `Çeviri hatası: ${msg || 'Argos servisi henüz başlatılmadı. Donanım / Ana Komuta panelinden servisi başlatın.'}`
        );
      } else {
        setTranslated(`${isEn ? 'Connection error:' : 'Bağlantı hatası:'} ${msg}`);
      }
    } finally {
      if (trAbortRef.current === ac) trAbortRef.current = null;
      if (!ac.signal.aborted) {
        setTrBusy(false);
        setTrProg('');
      }
    }
  };

  const translatePage = async () => {
    const selTxt = (window.getSelection()?.toString() || '').trim();
    const targetTxt = selTxt.length >= 2 && textLayerRef.current && window.getSelection()?.anchorNode && textLayerRef.current.contains(window.getSelection()!.anchorNode)
      ? selTxt
      : pageText;
    if (!targetTxt.trim()) return;
    await translateTextList([{ num: pageNum, text: targetTxt }]);
  };

  const translateMultiPages = async (count = 5) => {
    if (!pdfDoc) return;
    const endPage = Math.min(numPages || pageNum, pageNum + count - 1);
    const items: { num: number; text: string }[] = [];
    for (let p = pageNum; p <= endPage; p++) {
      try {
        const pg = await pdfDoc.getPage(p);
        const tc = await pg.getTextContent();
        const txt = (tc.items || [])
          .map((it: any) => `${it.str || ''}${it.hasEOL ? '\n' : ' '}`)
          .join('')
          .replace(/\n{3,}/g, '\n\n')
          .trim();
        if (txt) items.push({ num: p, text: txt });
      } catch {}
    }
    if (items.length === 0 && pageText.trim()) {
      items.push({ num: pageNum, text: pageText });
    }
    await translateTextList(items);
  };

  const copyText = async () => {
    const val = translated || pageText;
    if (!val) return;
    try { await navigator.clipboard.writeText(val); } catch {}
    try {
      const ta = document.createElement('textarea');
      ta.value = val;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      document.body.removeChild(ta);
    } catch {}
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const runFindInPdf = async () => {
    const term = findQ.trim().toLowerCase();
    if (!pdfDoc || !term) {
      setFindHits([]);
      return;
    }
    const seq = ++findAbortRef.current;
    setFindBusy(true);
    setFindHits([]);
    const hits: number[] = [];
    const maxScan = Math.min(numPages, 600);
    for (let p = 1; p <= maxScan; p++) {
      if (findAbortRef.current !== seq) return;
      try {
        const pg = await pdfDoc.getPage(p);
        const tc = await pg.getTextContent();
        const raw = tc.items.map((it: any) => it.str).join(' ').toLowerCase();
        if (raw.includes(term)) {
          hits.push(p);
          setFindHits([...hits]);
        }
      } catch {}
    }
    if (findAbortRef.current === seq) {
      setFindBusy(false);
      if (hits.length > 0 && !hits.includes(pageNum)) {
        setPageNum(hits[0]);
      }
    }
  };

  const categories = Array.from(new Set(pdfs.map((p) => p.category)));
  const visible = pdfs.filter(
    (p) => (catFilter === 'ALL' || p.category === catFilter) && (!q.trim() || p.name.toLowerCase().includes(q.toLowerCase()))
  );

  const centerCols = showLeft && showRight ? 'lg:col-span-6' : showLeft || showRight ? 'lg:col-span-9' : 'lg:col-span-12';

  const activeDlHref = activeRawUrl
    ? (activeRawUrl.startsWith('/kiwix/')
        ? `${activeRawUrl}${activeRawUrl.includes('?') ? '&' : '?'}__dl=1`
        : activeRawUrl.startsWith('/api/pdf')
          ? `${activeRawUrl}${activeRawUrl.includes('?') ? '&' : '?'}dl=1`
          : activeRawUrl)
    : '';
  const activeDlName = decodeURIComponent(
    (activeFile.split('/').pop() || 'document.pdf').split(/[?#]/)[0] || 'document.pdf'
  );

  return (
    <div className={isFs ? 'fixed inset-0 z-50 bg-[#050811] p-2 flex flex-col gap-2' : 'grid grid-cols-1 gap-3 lg:grid-cols-12'}>
      {/* Left File Tree & Bookmarks */}
      {!isFs && showLeft && (
        <div className="space-y-2 rounded-lg border border-[#334155] bg-[#111827] p-3 lg:col-span-3 max-h-[800px] flex flex-col">
          <div className="flex gap-1 text-[11px] font-semibold">
            <button
              onClick={() => setLeftTab('files')}
              className={`flex-1 rounded border py-1 ${leftTab === 'files' ? 'border-[#f59e0b] bg-[#f59e0b]/15 text-[#ffc174]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}
            >
              <FileText className="inline h-3 w-3 mr-1" />{isEn ? `Manuals (${pdfs.length})` : `Kitaplık (${pdfs.length})`}
            </button>
            <button
              onClick={() => setLeftTab('outline')}
              className={`flex-1 rounded border py-1 ${leftTab === 'outline' ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}
            >
              <ListTree className="inline h-3 w-3 mr-1" />{isEn ? `Outline (${outline.length})` : `İçindekiler (${outline.length})`}
            </button>
          </div>
          {leftTab === 'files' ? (
            <>
              <input
                value={q}
                onChange={(e) => setQ(e.target.value)}
                placeholder={isEn ? 'Search PDF manuals...' : 'PDF kılavuz ara...'}
                className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#f8fafc]"
              />
              <div className="flex items-center gap-1.5">
                <select
                  value={catFilter}
                  onChange={(e) => setCatFilter(e.target.value)}
                  className="flex-1 min-w-0 rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-xs text-[#7bd0ff]"
                >
                  <option value="ALL">{isEn ? `All Categories (${pdfs.length} Manuals)` : `Tüm Kategoriler (${pdfs.length} Ana Kılavuz)`}</option>
                  {categories.map((c) => <option key={c} value={c}>{c}</option>)}
                </select>
                <button
                  onClick={() => loadPdfs(true)}
                  title={isEn ? 'Refresh PDF list' : 'PDF listesini yenile'}
                  className="rounded border border-[#334155] bg-[#0b1120] p-1.5 text-[#7bd0ff] hover:border-[#f59e0b]"
                >
                  <RotateCw className="h-3.5 w-3.5" />
                </button>
              </div>
              <div className="flex-1 overflow-y-auto divide-y divide-[#1e293b]">
                {visible.map((p) => (
                  <button
                    key={p.path}
                    onClick={() => openPdf(p.path, 1)}
                    className={`w-full text-left py-2 px-2 text-xs rounded ${activeFile === p.path ? 'bg-[#f59e0b]/20 text-[#ffc174] font-semibold' : 'text-[#cbd5e1] hover:bg-[#191f2f]'}`}
                  >
                    <div className="truncate"><FileText className="inline h-3 w-3 mr-1" />{p.name}</div>
                    <div className="text-[10px] text-[#94a3b8]">{(p.size / 1048576).toFixed(1)} MB • {p.category}</div>
                  </button>
                ))}
              </div>
            </>
          ) : (
            <div className="flex-1 overflow-y-auto divide-y divide-[#1e293b]">
              {outline.map((o, i) => (
                <button
                  key={`${o.page}-${i}`}
                  onClick={() => setPageNum(Math.min(numPages || 1, Math.max(1, o.page)))}
                  style={{ paddingLeft: `${8 + Math.min(o.level, 3) * 12}px` }}
                  className="w-full text-left py-1.5 pr-2 text-xs text-[#cbd5e1] hover:bg-[#191f2f] flex items-center justify-between gap-2"
                >
                  <span className="truncate">{o.title}</span>
                  <span className="shrink-0 font-mono text-[10px] text-[#7bd0ff]">p.{o.page}</span>
                </button>
              ))}
              {outline.length === 0 && (
                <div className="p-4 text-center text-xs text-[#94a3b8]">
                  <BookOpen className="mx-auto mb-1.5 h-5 w-5 opacity-50" />
                  {isEn ? 'This PDF has no embedded outline bookmarks.' : 'Bu PDF içinde gömülü bölüm başlığı (İçindekiler) bulunmuyor.'}
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {/* Center PDF.js Canvas */}
      <div className={`rounded-lg border border-[#334155] bg-[#111827] flex flex-col overflow-hidden ${isFs ? 'flex-1 h-full' : `${centerCols} h-[800px]`}`}>
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#334155] bg-[#080e1d] px-3 py-2 text-xs">
          <div className="flex items-center gap-1.5">
            {!isFs && (
              <button
                onClick={() => setShowLeft((v) => !v)}
                className={`rounded border px-2 py-1 text-[11px] font-semibold flex items-center gap-1 transition ${
                  showLeft ? 'border-[#334155] text-[#cbd5e1] hover:border-[#f59e0b]' : 'border-[#f59e0b]/60 bg-[#f59e0b]/15 text-[#ffc174]'
                }`}
                title={isEn ? 'Hide/show library sidebar' : 'Kitaplık panelini gizle/göster'}
              >
                {showLeft ? <PanelLeftClose className="h-3.5 w-3.5" /> : <PanelLeftOpen className="h-3.5 w-3.5" />}
                <span className="hidden sm:inline">{showLeft ? (isEn ? 'Library' : 'Kitaplık') : (isEn ? 'Show Library' : 'Kitaplığı Aç')}</span>
              </button>
            )}
            <button onClick={() => setPageNum((p) => Math.max(1, p - 1))} className="rounded border border-[#334155] p-1 hover:border-[#f59e0b]"><ChevronLeft className="h-4 w-4" /></button>
            <span className="font-mono text-[#7bd0ff]">{isEn ? 'Page' : 'Sayfa'}</span>
            <input
              value={pageInput}
              onChange={(e) => setPageInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && jumpToPage()}
              className="w-12 rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-center font-mono text-xs text-[#f8fafc]"
            />
            <span className="font-mono text-[#94a3b8]">/ {numPages || '–'}</span>
            <button onClick={jumpToPage} className="rounded border border-[#334155] px-1.5 py-0.5 text-[11px] text-[#cbd5e1]">{isEn ? 'Go' : 'Git'}</button>
            <button onClick={() => setPageNum((p) => Math.min(numPages, p + 1))} className="rounded border border-[#334155] p-1 hover:border-[#f59e0b]"><ChevronRight className="h-4 w-4" /></button>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button onClick={() => setScale((s) => Math.max(0.5, Number((s - 0.15).toFixed(2))))} className="rounded border border-[#334155] p-1"><ZoomOut className="h-3.5 w-3.5" /></button>
            <span className="font-mono">{Math.round(scale * 100)}%</span>
            <button onClick={() => setScale((s) => Math.min(2.8, Number((s + 0.15).toFixed(2))))} className="rounded border border-[#334155] p-1"><ZoomIn className="h-3.5 w-3.5" /></button>
            <button onClick={fitWidth} className="rounded border border-[#334155] px-2 py-0.5 text-[11px] text-[#cbd5e1] hover:border-[#38bdf8]">{isEn ? 'Fit' : 'Sığdır'}</button>
            <button
              onClick={() => setFindOpen((v) => !v)}
              className={`rounded border px-2 py-0.5 text-[11px] ${findOpen ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] text-[#cbd5e1]'}`}
              title={isEn ? 'Search inside PDF (Ctrl+F)' : 'PDF içinde metin ara (Ctrl+F)'}
            >
              <Search className="inline h-3.5 w-3.5" />
            </button>
            <button onClick={() => setRotation((r) => (r + 90) % 360)} className="rounded border border-[#334155] p-1 text-[#cbd5e1]" title={isEn ? 'Rotate 90°' : '90° Döndür'}><RotateCw className="h-3.5 w-3.5" /></button>
            <button
              onClick={() => setNightMode((v) => !v)}
              className={`rounded border px-2 py-0.5 text-[11px] ${nightMode ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]' : 'border-[#334155] text-[#cbd5e1]'}`}
              title={isEn ? 'Night reading filter' : 'Gece okuma filtresi'}
            >
              {nightMode ? <Sun className="inline h-3.5 w-3.5 mr-1" /> : <Moon className="inline h-3.5 w-3.5 mr-1" />}{isEn ? 'Night' : 'Gece'}
            </button>
            <button
              onClick={() => setIsFs((v) => !v)}
              className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-0.5 font-bold text-[#7bd0ff]"
            >
              {isFs ? <><Minimize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Exit' : 'Küçült'}</> : <><Maximize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Fullscreen' : 'Tam Ekran'}</>}
            </button>
            {activeDlHref && (
              <a
                href={activeDlHref}
                download={activeDlName}
                className="rounded border border-[#334155] px-2 py-0.5 text-[11px] text-[#cbd5e1] hover:border-[#f59e0b]"
                title={isEn ? 'Save PDF file to disk' : 'Ham PDF dosyasını bilgisayara kaydet'}
              >
                {isEn ? 'Save ↓' : 'İndir ↓'}
              </a>
            )}
            {!isFs && (
              <button
                onClick={() => setShowRight((v) => !v)}
                className={`rounded border px-2 py-1 text-[11px] font-semibold flex items-center gap-1 transition ${
                  showRight ? 'border-[#334155] text-[#cbd5e1] hover:border-[#f59e0b]' : 'border-[#38bdf8]/60 bg-[#38bdf8]/15 text-[#7bd0ff]'
                }`}
                title={isEn ? 'Hide/show translate panel' : 'Çeviri panelini gizle/göster'}
              >
                {showRight ? <PanelRightClose className="h-3.5 w-3.5" /> : <PanelRightOpen className="h-3.5 w-3.5" />}
                <span className="hidden sm:inline">{showRight ? (isEn ? 'Translate' : 'Çeviri') : (isEn ? 'Show Translate' : 'Çeviriyi Aç')}</span>
              </button>
            )}
          </div>
        </div>
        {findOpen && (
          <div className="flex flex-wrap items-center gap-2 border-b border-[#1e293b] bg-[#0b1120] px-3 py-1.5 text-xs">
            <input
              autoFocus
              value={findQ}
              onChange={(e) => setFindQ(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && runFindInPdf()}
              placeholder={isEn ? 'Find inside PDF...' : 'PDF içinde kelime ara...'}
              className="w-56 rounded border border-[#38bdf8]/50 bg-[#111827] px-2 py-1 text-xs text-[#f8fafc]"
            />
            <button onClick={runFindInPdf} className="rounded bg-[#38bdf8] px-2.5 py-1 font-bold text-[#0b1120]">
              {findBusy ? '...' : (isEn ? 'Find' : 'Ara')}
            </button>
            {findHits.length > 0 && (
              <div className="flex flex-wrap items-center gap-1 max-w-full overflow-x-auto">
                <span className="font-mono text-[10px] text-[#56e5a9] mr-1">{findHits.length} {isEn ? 'pages:' : 'sayfa:'}</span>
                {findHits.slice(0, 24).map((p) => (
                  <button
                    key={p}
                    onClick={() => setPageNum(p)}
                    className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${pageNum === p ? 'bg-[#f59e0b] text-[#0b1120] font-bold' : 'bg-[#1e293b] text-[#cbd5e1]'}`}
                  >
                    {p}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
        <div ref={viewportBoxRef} className="flex-1 overflow-auto bg-[#050811] p-4 flex flex-col items-center">
          <PdfOcrControls
            activeFile={activeFile}
            activeRawUrl={activeRawUrl}
            pageNum={pageNum}
            numPages={numPages}
            pageText={pageText}
            pdfLoading={pdfLoading}
            pdfErr={pdfErr}
            isFullscreen={isFs}
            onPageOcrText={(txt) => {
              setPageText(txt);
              setTranslated('');
              setShowRight(true);
            }}
            onOpenPdf={(rel, pg = 1) => openPdf(rel, pg)}
            onRefreshPdfs={() => loadPdfs(false)}
          />
          {pdfLoading && (
            <div className="mb-3 rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-4 py-2 font-mono text-xs text-[#7bd0ff]">
              ⏳ {isEn ? 'Loading PDF' : 'PDF yükleniyor'}{loadPct > 0 ? ` (${loadPct}%)` : '...'} {activeFile ? `— ${activeFile.split('/').pop()}` : ''}
            </div>
          )}
          {pdfErr && (
            <div className="mb-3 rounded border border-[#ffdad6]/40 bg-[#93000a]/40 px-3 py-2 text-xs text-[#ffb4ab] flex flex-wrap items-center gap-2">
              <span>{pdfErr}</span>
              {activeDlHref && (
                <a href={activeDlHref} download={activeDlName} className="underline font-bold text-[#ffc174]">
                  {isEn ? 'Save File Directly ↓' : 'Doğrudan Kaydet ↓'}
                </a>
              )}
            </div>
          )}
          {pdfDoc && !pdfErr ? (
            <div className="relative inline-block shadow-xl rounded bg-white">
              <canvas
                ref={canvasRef}
                className="block rounded bg-white"
                style={nightMode ? { filter: 'invert(0.92) hue-rotate(180deg)' } : undefined}
              />
              <div ref={textLayerRef} className="textLayer" />
            </div>
          ) : !pdfLoading && !pdfErr ? (
            <div className="my-auto max-w-md rounded-xl border border-[#1e293b] bg-[#0b1120] p-6 text-center space-y-2 text-xs text-[#94a3b8]">
              <FileText className="mx-auto h-7 w-7 text-[#f59e0b]/80" />
              <div className="font-bold text-sm text-[#f8fafc]">
                {isEn ? 'Select a PDF manual from the library' : 'Sol listeden bir PDF kılavuzu seçin'}
              </div>
              <p>
                {isEn
                  ? 'All PDF guides open completely offline via Range streaming, full-text search, OCR & Argos page translation.'
                  : 'Tüm PDF kılavuzlar çevrimdışı akış, metin arama, OCR tarama ve anlık Argos çevirisi ile burada açılır.'}
              </p>
            </div>
          ) : null}
        </div>
      </div>

      {/* Right Instant Page Translate & Ask AI */}
      {!isFs && showRight && (
        <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-3 lg:col-span-3 max-h-[800px] flex flex-col">
          <div className="flex flex-wrap gap-1.5">
            <select
              value={trDir}
              onChange={(e) => setTrDir(e.target.value as any)}
              className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-2 text-[11px] text-[#7bd0ff]"
            >
              <option value="auto_tr">{isEn ? 'Auto → TR' : 'Oto → TR'}</option>
              <option value="en_tr">EN → TR</option>
              <option value="tr_en">TR → EN</option>
            </select>
            <button onClick={translatePage} disabled={trBusy} className="flex-1 rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] disabled:opacity-50">
              <Languages className="inline h-3.5 w-3.5 mr-1" />{trBusy ? (trProg ? `${trProg}...` : (isEn ? 'Translating...' : 'Çevriliyor...')) : (isEn ? 'Translate' : 'Sayfayı Çevir')}
            </button>
            {pdfDoc && numPages > pageNum && !trBusy && (
              <button
                onClick={() => translateMultiPages(5)}
                title={isEn ? 'Translate next 5 pages of this book' : 'Kitabın sonraki 5 sayfasını ardışık çevir'}
                className="rounded border border-[#f59e0b]/45 bg-[#f59e0b]/10 px-2 py-2 text-[11px] font-bold text-[#ffc174] hover:bg-[#f59e0b]/20"
              >
                +5 {isEn ? 'pg' : 'syf'}
              </button>
            )}
            {trBusy && (
              <button
                onClick={() => {
                  try { trAbortRef.current?.abort(); } catch {}
                  setTrBusy(false);
                  setTrProg('');
                }}
                title={isEn ? 'Stop translation' : 'Çeviriyi durdur'}
                className="rounded border border-[#ffdad6]/40 bg-[#93000a]/60 px-2.5 py-2 text-xs font-bold text-[#ffb4ab]"
              >
                <Square className="inline h-3.5 w-3.5" />
              </button>
            )}
            <button
              onClick={() => pageText && onAskAi(
                isEn
                  ? `Summarize page ${pageNum} of this document and extract critical steps:\n\n${pageText.slice(0, 3200)}`
                  : `Bu belgenin ${pageNum}. sayfasını Türkçe özetle ve kritik noktaları çıkar:\n\n${pageText.slice(0, 3200)}`
              )}
              className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-2 text-xs font-bold text-[#7bd0ff]"
            >
              <Bot className="inline h-3.5 w-3.5 mr-1" />AI
            </button>
            <button onClick={copyText} className="rounded border border-[#334155] px-2.5 py-2 text-xs text-[#cbd5e1]" title={isEn ? 'Copy text' : 'Metni kopyala'}>
              <Copy className="inline h-3.5 w-3.5" />{copied ? '✓' : ''}
            </button>
          </div>
          {translated && (
            <button onClick={() => setTranslated('')} className="text-left text-[11px] text-[#94a3b8] hover:text-[#7bd0ff]">
              {isEn ? '← Return to original page text' : '← Orijinal sayfa metnine dön'}
            </button>
          )}
          <div className="flex-1 overflow-y-auto rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs leading-relaxed text-[#e2e8f0] whitespace-pre-wrap">
            {translated || pageText || (isEn ? 'Open any PDF page to view extracted text & offline Argos translation here.' : 'Bir PDF sayfası açtığınızda metin ve anlık Argos çevirisi burada görünür.')}
          </div>
        </div>
      )}
    </div>
  );
}
