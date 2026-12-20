import { useEffect, useRef, useState } from 'react';
import { ArrowLeft, ArrowRight, BookOpen, Bot, ExternalLink, HeartPulse, Home, Languages, MapPin, Maximize2, Minimize2, RotateCw, Search, X } from 'lucide-react';
import { useLang } from '../i18n';
import type { PageId } from '../types';

export function UniversalSearchKiwix({
  initialQuery,
  usbRoot,
  zimCount = 0,
  visible: isPageVisible = true,
  onAskAi,
  onOpenPdf,
  onOpenMapPin,
  onNavigate,
}: {
  initialQuery?: string;
  usbRoot?: string;
  zimCount?: number;
  visible?: boolean;
  onAskAi: (text: string) => void;
  onOpenPdf?: (file: string, page: number) => void;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
  onNavigate?: (p: PageId) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [tab, setTab] = useState<'reader' | 'library'>('reader');
  const [q, setQ] = useState(initialQuery || '');
  const [searchRes, setSearchRes] = useState<{ kiwix_books: any[]; rag: any[]; provinces?: any[]; pois?: any[]; nomad?: any[] } | null>(null);
  const [books, setBooks] = useState<any[]>([]);
  const [zimCatFilter, setZimCatFilter] = useState('all');
  const [iframeSrc, setIframeSrc] = useState('/kiwix/');
  const [trMode, setTrMode] = useState<'orig' | 'side' | 'tr'>('orig');
  const [trDir, setTrDir] = useState<'en_tr' | 'tr_en'>('en_tr');
  const [translatedParas, setTranslatedParas] = useState<{ orig: string; tr: string }[]>([]);
  const [translating, setTranslating] = useState(false);
  const [trErr, setTrErr] = useState('');
  const [isFs, setIsFs] = useState(false);
  const [frameTitle, setFrameTitle] = useState(isEn ? 'Kiwix Offline Encyclopedia' : 'Kiwix Çevrimdışı Ansiklopedi');
  const [frameUrl, setFrameUrl] = useState('/kiwix/');
  const ifrRef = useRef<HTMLIFrameElement>(null);
  const trAbortRef = useRef<AbortController | null>(null);
  const refTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const onK = (e: KeyboardEvent) => { if (e.key === 'Escape') setIsFs(false); };
    window.addEventListener('keydown', onK);
    return () => window.removeEventListener('keydown', onK);
  }, []);

  const loadBooks = async () => {
    try {
      const r = await fetch('/api/kiwix/books');
      const j = await r.json();
      setBooks(j.books || []);
    } catch {}
  };

  useEffect(() => {
    loadBooks();
    const onRef = () => {
      loadBooks();
      if (refTimerRef.current) clearTimeout(refTimerRef.current);
      if (zimCount > 0) refTimerRef.current = window.setTimeout(loadBooks, 1200);
      const freshUrl = `/kiwix/?_r=${Date.now()}`;
      setIframeSrc(freshUrl);
      if (ifrRef.current) ifrRef.current.src = freshUrl;
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => {
      window.removeEventListener('siginak-refresh', onRef);
      if (refTimerRef.current) clearTimeout(refTimerRef.current);
    };
  }, [zimCount]);

  useEffect(() => {
    setSearchRes(null);
    setTrMode('orig');
    setTranslatedParas([]);
    setTrErr('');
    if (usbRoot || zimCount > 0 || (isPageVisible && books.length === 0)) {
      loadBooks();
      const freshUrl = `/kiwix/?_r=${Date.now()}`;
      setIframeSrc(freshUrl);
      if (ifrRef.current) ifrRef.current.src = freshUrl;
    }
  }, [usbRoot]);

  useEffect(() => {
    if (zimCount > 0 || (isPageVisible && books.length === 0)) {
      loadBooks();
    }
  }, [zimCount, isPageVisible]);

  useEffect(() => {
    if (!isPageVisible) return;
    const id = setInterval(syncFrameMeta, 700);
    return () => clearInterval(id);
  }, [isPageVisible]);

  useEffect(() => {
    if (initialQuery) {
      setQ(initialQuery);
      runSearch(initialQuery);
    }
  }, [initialQuery]);

  const goIframe = (url: string) => {
    setIframeSrc(url);
    if (ifrRef.current) ifrRef.current.src = url;
  };

  const runSearch = async (term = q) => {
    if (!term.trim()) return;
    try {
      const r = await fetch(`/api/search?q=${encodeURIComponent(term)}`);
      if (r.ok) setSearchRes(await r.json());
    } catch {}
    setTab('reader');
    goIframe(`/kiwix/search?pattern=${encodeURIComponent(term)}`);
  };

  const toggleZim = async (filename: string, enabled: boolean) => {
    await fetch('/api/kiwix/toggle', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ filename, enabled }),
    });
    loadBooks();
  };

  const getArticleDocument = (): Document | null => {
    const doc = ifrRef.current?.contentDocument || null;
    if (!doc) return null;
    try {
      const inner = doc.getElementById('content_iframe') as HTMLIFrameElement | null;
      if (inner?.contentDocument) return inner.contentDocument;
    } catch {}
    return doc;
  };

  const resolveArticleRealPath = (doc: Document | null): string => {
    try {
      const cw = ifrRef.current?.contentWindow;
      const vHash = (cw?.location?.hash || '').replace(/^#/, '').trim();
      if (vHash && !vHash.startsWith('?')) {
        return vHash.startsWith('/kiwix/') ? vHash : `/kiwix/content/${vHash.replace(/^\/+/, '')}`;
      }
    } catch {}
    try {
      const injected = (doc?.defaultView as (Window & { __sigRealPq?: string }) | null)?.__sigRealPq;
      if (injected) return injected;
    } catch {}
    try {
      const p = doc?.location?.pathname || '';
      if (p.startsWith('/kiwix/')) return p + (doc?.location?.search || '');
    } catch {}
    return '/kiwix/';
  };

  const bindPdfInterceptor = (doc: Document | null) => {
    if (!doc) return;
    const extractPdfUrl = (a: (HTMLAnchorElement & { _no_rewrite?: boolean }) | null): string | null => {
      if (!a) return null;
      const prev = a._no_rewrite;
      try { a._no_rewrite = true; } catch {}
      let raw = '';
      try { raw = (window.Element.prototype.getAttribute.call(a, 'href') || '').trim(); } catch {
        try { raw = (a.getAttribute('href') || '').trim(); } catch {}
      }
      let abs = '';
      try { abs = (a.href || '').trim(); } catch {}
      try { a._no_rewrite = prev; } catch {}

      const hashMatch =
        abs.match(/\/kiwix\/viewer#([^\s]+\.pdf(?:[?#][^\s]*)?)$/i) ||
        raw.match(/^(?:\.\/|\/kiwix\/)?viewer#([^\s]+\.pdf(?:[?#][^\s]*)?)$/i);
      if (hashMatch) {
        return '/kiwix/content/' + hashMatch[1].replace(/^\/+/, '');
      }

      const realPath = resolveArticleRealPath(doc);
      const bookMatch = realPath.match(/^(\/kiwix\/content\/([^/?#]+))(?:\/([^/?#]+))?/);
      const cand = raw || abs;
      if (!cand || cand.startsWith('#') || cand.startsWith('javascript:')) return null;

      if (/^https?:\/\//i.test(cand)) {
        try {
          const u = new URL(cand);
          if (u.origin === window.location.origin) {
            if (/\/kiwix\/viewer$/i.test(u.pathname) && /\.pdf(?:$|[?#])/i.test(u.hash)) {
              return '/kiwix/content/' + u.hash.slice(1).replace(/^\/+/, '');
            }
            if (/\.pdf(?:$|[?#])/i.test(u.pathname + u.search)) {
              return u.pathname + u.search;
            }
          }
          // Handle Wombat-spoofed archived domain URLs like https://www.survivorlibrary.com/library/book.pdf
          if (bookMatch && /\.pdf(?:$|[?#])/i.test(u.pathname + u.search)) {
            return `${bookMatch[1]}/${u.host}${u.pathname}${u.search}`;
          }
        } catch {}
        return null;
      }

      if (/\.pdf(?:$|[?#])/i.test(cand)) {
        try {
          // Resolve against UNSPOOFED Kiwix path instead of Wombat-spoofed doc.baseURI
          const u = new URL(cand, `${window.location.origin}${realPath}`);
          if (/\.pdf(?:$|[?#])/i.test(u.pathname + u.search)) {
            return u.pathname + u.search;
          }
        } catch {}
      }

      if (/\.pdf(?:$|[?#])/i.test(abs)) {
        try {
          const uA = new URL(abs);
          if (bookMatch && /\.pdf(?:$|[?#])/i.test(uA.pathname + uA.search)) {
            if (uA.pathname.startsWith('/kiwix/')) return uA.pathname + uA.search;
            return `${bookMatch[1]}/${uA.host || bookMatch[3] || ''}${uA.pathname}${uA.search}`;
          }
        } catch {}
      }
      return null;
    };

    try {
      doc.querySelectorAll('a[download], a[href*=".pdf"], a[href*=".PDF"]').forEach((el) => {
        if (extractPdfUrl(el as HTMLAnchorElement)) {
          el.removeAttribute('download');
          el.removeAttribute('target');
        }
      });
    } catch {}

    const marked = doc as Document & { __sigPdfBound?: boolean };
    if (marked.__sigPdfBound) return;
    marked.__sigPdfBound = true;
    // Use outer clean native EventTarget prototype so Wombat inside iframe cannot wrap our listener!
    window.EventTarget.prototype.addEventListener.call(
      doc,
      'click',
      (ev: Event) => {
        const me = ev as MouseEvent;
        const target = me.target as HTMLElement | null;
        const anchor = target?.closest?.('a') as HTMLAnchorElement | null;
        const pdfUrl = extractPdfUrl(anchor);
        if (pdfUrl) {
          ev.preventDefault();
          ev.stopPropagation();
          (ev as Event & { stopImmediatePropagation?: () => void }).stopImmediatePropagation?.();
          try {
            anchor?.removeAttribute('download');
            anchor?.removeAttribute('target');
          } catch {}
          onOpenPdf?.(pdfUrl, 1);
        }
      },
      true
    );
  };

  const syncFrameMeta = () => {
    try {
      const cw = ifrRef.current?.contentWindow;
      if (!cw) return;
      const loc = cw.location;
      if (loc?.pathname) {
        setFrameUrl(loc.pathname + (loc.search || '') + (loc.hash || ''));
      }
      bindPdfInterceptor(cw.document || null);
      const articleDoc = getArticleDocument();
      bindPdfInterceptor(articleDoc);
      const innerPath = articleDoc?.location?.pathname || '';
      const rawTitle = (articleDoc && !innerPath.endsWith('/blank.html') ? articleDoc.title : '') || cw.document?.title || '';
      if (rawTitle) setFrameTitle(rawTitle);
    } catch {}
  };

  const clearInlineTwp = (doc: Document) => {
    doc.querySelectorAll('.sig-twp-tr').forEach((el) => el.remove());
    doc.querySelectorAll('[data-sig-orig-html]').forEach((el) => {
      const h = el as HTMLElement;
      if (h.dataset.sigOrigHtml !== undefined) {
        h.innerHTML = h.dataset.sigOrigHtml;
        delete h.dataset.sigOrigHtml;
      }
      if (h.dataset.sigOrigBg !== undefined) {
        h.style.backgroundColor = h.dataset.sigOrigBg;
        delete h.dataset.sigOrigBg;
      }
      if (h.dataset.sigOrigBorder !== undefined) {
        h.style.borderLeft = h.dataset.sigOrigBorder;
        delete h.dataset.sigOrigBorder;
      }
      if (h.dataset.sigOrigPad !== undefined) {
        h.style.paddingLeft = h.dataset.sigOrigPad;
        delete h.dataset.sigOrigPad;
      }
    });
  };

  const translateActiveArticle = async (mode: 'orig' | 'side' | 'tr') => {
    try { trAbortRef.current?.abort(); } catch {}
    trAbortRef.current = null;
    setTrMode(mode);
    setTrErr('');
    const doc = getArticleDocument();
    if (mode === 'orig') {
      if (doc) clearInlineTwp(doc);
      setTranslatedParas([]);
      setTranslating(false);
      return;
    }
    try {
      if (!doc) {
        setTrErr(isEn ? 'Open a Kiwix page first.' : 'Önce bir Kiwix sayfası açın.');
        return;
      }
      clearInlineTwp(doc);
      const pathNow = resolveArticleRealPath(doc);
      if (pathNow === '/kiwix/' && doc.querySelector('.kiwixHomeBody')) {
        setTrErr(
          isEn
            ? 'You are on the Kiwix library index — open any book/article first, then click Translate.'
            : 'Şu an Kiwix ana katalogundasınız — önce herhangi bir kitap/makale açın, ardından çeviri butonuna basın.'
        );
        return;
      }
      const rawNodes = Array.from(doc.querySelectorAll('h1, h2, h3, h4, h5, p, li, dd, dt, blockquote, figcaption, td, th'));
      const seenEls = new Set<HTMLElement>();
      const matched: { el: HTMLElement; text: string }[] = [];
      for (const n of rawNodes) {
        const h = n as HTMLElement;
        if (h.classList.contains('sig-twp-tr')) continue;
        if (h.closest('nav, .mw-editsection, script, style, .kiwixToolbar')) continue;
        let p = h.parentElement;
        let hasMatchedParent = false;
        while (p) {
          if (seenEls.has(p)) { hasMatchedParent = true; break; }
          p = p.parentElement;
        }
        if (hasMatchedParent) continue;
        const txt = (h.innerText || h.textContent || '').trim();
        if (txt.length > 4 && !txt.includes('.mw-parser-output')) {
          seenEls.add(h);
          matched.push({ el: h, text: txt.slice(0, 24000) });
        }
        if (matched.length >= 2000) break;
      }
      if (!matched.length) {
        setTrErr(isEn ? 'No translatable article paragraphs found on this page. Open an article first.' : 'Bu sayfada çevrilecek makale paragrafı bulunamadı. Önce bir makaleye girin.');
        return;
      }
      const ac = new AbortController();
      trAbortRef.current = ac;
      setTranslating(true);
      setTranslatedParas([]);
      const [srcL, tgtL] = trDir === 'tr_en' ? ['tr', 'en'] : ['en', 'tr'];
      const outPairs: { orig: string; tr: string }[] = [];
      for (let i = 0; i < matched.length; i += 12) {
        if (ac.signal.aborted) break;
        const liveDoc = getArticleDocument();
        if (!liveDoc || resolveArticleRealPath(liveDoc) !== pathNow) break;
        const chunk = matched.slice(i, i + 12);
        const r = await fetch('/api/translate/translate-batch', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          signal: ac.signal,
          body: JSON.stringify({ items: chunk.map((c) => c.text), source: srcL, target: tgtL }),
        });
        const j = await r.json().catch(() => ({ error: `HTTP ${r.status}` }));
        if (!r.ok || j.error) {
          setTrErr(j.error || (isEn ? 'Argos translation service is not running — start it from Hardware/Dashboard.' : 'Argos çeviri servisi çalışmıyor — Donanım/Komuta üzerinden başlatın.'));
          break;
        }
        const trs: string[] = j.translatedItems || [];
        if (ac.signal.aborted || getArticleDocument() !== liveDoc) break;
        chunk.forEach((c, idx) => {
          const trText = (trs[idx] || '').trim() || c.text;
          outPairs.push({ orig: c.text, tr: trText });
          try {
            if (!c.el.isConnected) return;
            if (mode === 'tr') {
              c.el.dataset.sigOrigHtml = c.el.innerHTML;
              c.el.dataset.sigOrigBg = c.el.style.backgroundColor || '';
              c.el.dataset.sigOrigBorder = c.el.style.borderLeft || '';
              c.el.dataset.sigOrigPad = c.el.style.paddingLeft || '';
              c.el.textContent = trText;
              c.el.style.backgroundColor = 'rgba(16, 185, 129, 0.08)';
              c.el.style.borderLeft = '3px solid #10b981';
              c.el.style.paddingLeft = '6px';
            } else {
              const span = liveDoc.createElement('div');
              span.className = 'sig-twp-tr';
              span.textContent = trText;
              span.style.cssText = 'color:#0369a1;background:#f0f9ff;border-left:3px solid #38bdf8;padding:3px 8px;margin:4px 0 8px 0;border-radius:4px;font-size:0.92em;line-height:1.5';
              c.el.insertAdjacentElement('afterend', span);
            }
          } catch {}
        });
        setTranslatedParas([...outPairs]);
      }
    } catch (e: any) {
      if (e?.name !== 'AbortError') {
        setTrErr(String(e?.message || e || (isEn ? 'Translation error' : 'Çeviri hatası')));
      }
    }
    setTranslating(false);
  };

  const summarizeArticle = () => {
    try {
      const doc = getArticleDocument();
      const txt = (doc?.body?.innerText || '').trim().slice(0, 3500);
      if (txt.length > 20) {
        onAskAi(isEn ? `Summarize this Kiwix encyclopedia page step by step:\n\n${txt}` : `Aşağıdaki Kiwix ansiklopedi sayfasını Türkçe ve adım adım özetle:\n\n${txt}`);
      } else {
        setTrErr(isEn ? 'No article content found to summarize — open a Kiwix article first.' : 'Özetlenecek makale içeriği bulunamadı — önce bir Kiwix makalesi açın.');
      }
    } catch {}
  };

  const filteredBooks = books.filter((b) => {
    if (zimCatFilter === 'tr') return String(b.path || '').includes('01_TURKCE');
    if (zimCatFilter === 'med') return String(b.path || '').includes('02_TIP');
    if (zimCatFilter === 'surv') return String(b.path || '').includes('03_HAYATTA');
    if (zimCatFilter === 'enc') return String(b.path || '').includes('04_ANSIKLOPEDI');
    if (zimCatFilter === 'map') return String(b.path || '').includes('Kiwix_Maps');
    if (zimCatFilter === 'edu') {
      const s = `${b.filename || ''} ${b.title || ''} ${b.description || ''}`.toLowerCase();
      return /(ted|phet|khan|wikibooks|wikiversity|mit|scratch|freecodecamp|coursera)/.test(s);
    }
    return true;
  });

  return (
    <div className="space-y-3">
      {/* Top search & view toggle */}
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3">
        <div className="relative flex-1 min-w-[240px]">
          <Search className="absolute left-3 top-2.5 h-4 w-4 text-[#94a3b8]" />
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && runSearch()}
            placeholder={isEn ? 'Search Wikipedia, Survivor Library, Medical PDF or ZIM...' : 'Wikipedia, Survivor Library, Tıp PDF veya ZIM arşivi ara...'}
            className="w-full rounded border border-[#334155] bg-[#0b1120] py-2 pl-9 pr-3 text-xs text-[#f8fafc]"
          />
        </div>
        <button onClick={() => runSearch()} className="rounded bg-[#f59e0b] px-4 py-2 text-xs font-bold text-[#0b1120]">
          {isEn ? 'Universal Search' : 'Evrensel Ara'}
        </button>
        <button
          onClick={() => setTab('reader')}
          className={`rounded border px-3 py-2 text-xs font-semibold ${tab === 'reader' ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
        >
          {isEn ? 'Reader & Side-by-Side Translate' : 'Okuyucu & Yan Yana Çeviri'}
        </button>
        <button
          onClick={() => setTab('library')}
          className={`rounded border px-3 py-2 text-xs font-semibold ${tab === 'library' ? 'border-[#38bdf8] bg-[#38bdf8]/15 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
        >
          {isEn ? `Library Manager (${books.length} ZIM)` : `Kütüphane Yöneticisi (${books.length} ZIM)`}
        </button>
      </div>

      {tab === 'library' ? (
        <div className="space-y-3">
          <div className="flex flex-wrap gap-1.5 text-xs">
            {[
              ['all', isEn ? `All (${books.length})` : `Tümü (${books.length})`],
              ['tr', isEn ? '01 Turkish' : '01 Türkçe'],
              ['med', isEn ? '02 Medical & Health' : '02 Tıp & Sağlık'],
              ['surv', isEn ? '03 Survival & Repair' : '03 Hayatta Kalma & Tamir'],
              ['enc', isEn ? '04 Encyclopedia' : '04 Ansiklopedi'],
              ['map', isEn ? '05 Region Maps ZIM' : '05 Bölge Harita ZIM'],
              ['edu', isEn ? '06 Education (TED/PhET)' : '06 Eğitim (TED / PhET / Khan)'],
            ].map(([id, lbl]) => (
              <button
                key={id}
                onClick={() => setZimCatFilter(id)}
                className={`rounded border px-3 py-1.5 font-semibold ${zimCatFilter === id ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#111827] text-[#cbd5e1]'}`}
              >
                {lbl}
              </button>
            ))}
            <a
              href="/opds/education"
              target="_blank"
              rel="noreferrer"
              className="ml-auto rounded border border-[#10b981]/40 bg-[#10b981]/15 px-3 py-1.5 font-mono font-semibold text-[#6ee7b7] hover:bg-[#10b981]/25"
            >
              OPDS /opds/education ↗
            </a>
          </div>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {filteredBooks.map((b) => (
              <div key={b.id || b.filename} className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-col justify-between gap-3">
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <span className="text-sm font-bold text-[#f8fafc]">{b.title || b.filename}</span>
                    <input
                      type="checkbox"
                      checked={b.enabled !== 'false'}
                      onChange={(e) => toggleZim(b.filename, e.target.checked)}
                      className="h-4 w-4 accent-[#f59e0b]"
                      title={isEn ? 'Toggle active/inactive in library.xml' : 'library.xml içinde aktif/pasif yap'}
                    />
                  </div>
                  <p className="mt-1 text-xs text-[#94a3b8] line-clamp-2">{b.description}</p>
                  <div className="mt-2 flex flex-wrap gap-1.5 font-mono text-[10px]">
                    <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[#7bd0ff]">{b.language || 'und'}</span>
                    <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[#cbd5e1]">{b.date || ''}</span>
                    <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[#56e5a9]">
                      {b.articleCount ? `${Number(b.articleCount).toLocaleString(isEn ? 'en-US' : 'tr-TR')} ${isEn ? 'articles' : 'madde'}` : b.filename}
                    </span>
                  </div>
                </div>
                <button
                  onClick={() => {
                    const slug = String(b.filename || '').replace(/\.zim$/i, '');
                    const targetUrl = b.url ? (String(b.url).startsWith('/kiwix') ? b.url : `/kiwix${String(b.url).startsWith('/') ? '' : '/'}${b.url}`) : `/kiwix/content/${slug}`;
                    goIframe(targetUrl);
                    setTab('reader');
                  }}
                  className="rounded border border-[#334155] bg-[#191f2f] py-1.5 text-xs font-semibold text-[#f8fafc] hover:border-[#f59e0b]"
                >
                  <BookOpen className="inline h-3.5 w-3.5 mr-1 text-[#38bdf8]" />{isEn ? 'Open in Reader' : 'Okuyucuda Aç'}
                </button>
              </div>
            ))}
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-12">
          {/* Left Quick Results (4 Sources: RAG, Kiwix, Map POI/Provinces, NOMAD) */}
          {searchRes && (
            <div className="space-y-2 rounded-lg border border-[#334155] bg-[#111827] p-3 lg:col-span-3 max-h-[760px] overflow-y-auto">
              <div className="flex items-center justify-between border-b border-[#1e293b] pb-1.5">
                <span className="font-mono text-[11px] font-bold text-[#f8fafc]">{isEn ? 'Universal Results' : 'Evrensel Sonuçlar'}</span>
                <button
                  onClick={() => setSearchRes(null)}
                  className="rounded border border-[#334155] p-0.5 text-[#94a3b8] hover:text-white"
                  title={isEn ? 'Close search sidebar' : 'Arama kenar çubuğunu kapat'}
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
              <div className="font-mono text-[11px] font-bold text-[#f59e0b]">PDF / RAG ({searchRes.rag?.length || 0})</div>
              {(searchRes.rag || []).map((r: any, i: number) => (
                <button
                  key={i}
                  onClick={() => onOpenPdf?.(r.file, Number(r.page) || 1)}
                  className="w-full text-left rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs hover:border-[#f59e0b]"
                >
                  <div className="font-semibold text-[#38bdf8] truncate">{r.file} (s.{r.page}) ↗</div>
                  <p className="mt-1 text-[11px] text-[#94a3b8] line-clamp-3">{r.content}</p>
                </button>
              ))}
              <div className="font-mono text-[11px] font-bold text-[#10b981] pt-2">{isEn ? 'KIWIX BOOKS' : 'KİWİX KİTAPLARI'} ({searchRes.kiwix_books?.length || 0})</div>
              {(searchRes.kiwix_books || []).map((b: any, i: number) => (
                <button
                  key={i}
                  onClick={() => goIframe(`/kiwix/content/${String(b.filename || '').replace(/\.zim$/i, '')}`)}
                  className="w-full text-left rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs hover:border-[#f59e0b]"
                >
                  <div className="font-semibold text-[#f8fafc]">{b.title}</div>
                  <div className="text-[10px] text-[#94a3b8] truncate">{b.filename}</div>
                </button>
              ))}
              {((searchRes.provinces?.length || 0) > 0 || (searchRes.pois?.length || 0) > 0) && (
                <>
                  <div className="font-mono text-[11px] font-bold text-[#7bd0ff] pt-2">
                    <MapPin className="inline h-3 w-3 mr-1" />
                    {isEn ? 'MAP & EMERGENCY POIs' : 'HARİTA & ACİL POI'} ({(searchRes.provinces?.length || 0) + (searchRes.pois?.length || 0)})
                  </div>
                  {(searchRes.provinces || []).map((p: any, i: number) => (
                    <button
                      key={`prov_${i}`}
                      onClick={() => onOpenMapPin ? onOpenMapPin(Number(p.lat), Number(p.lon), p.name) : onNavigate?.('map')}
                      className="w-full text-left rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs hover:border-[#f59e0b]"
                    >
                      <div className="font-semibold text-[#fcd34d]">{p.name} ({p.count} POI) ↗</div>
                    </button>
                  ))}
                  {(searchRes.pois || []).map((p: any, i: number) => (
                    <button
                      key={`poi_${i}`}
                      onClick={() => onOpenMapPin ? onOpenMapPin(Number(p.lat), Number(p.lon), p.name) : onNavigate?.('map')}
                      className="w-full text-left rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs hover:border-[#f59e0b]"
                    >
                      <div className="font-semibold text-[#7bd0ff] truncate">{p.name}</div>
                      <div className="text-[10px] text-[#94a3b8] truncate">{p.province} {p.district ? `• ${p.district}` : ''} • {p.cat}</div>
                    </button>
                  ))}
                </>
              )}
              {(searchRes.nomad?.length || 0) > 0 && (
                <>
                  <div className="font-mono text-[11px] font-bold text-[#f472b6] pt-2">
                    <HeartPulse className="inline h-3 w-3 mr-1" />
                    NOMAD MEDICAL ({searchRes.nomad?.length || 0})
                  </div>
                  {(searchRes.nomad || []).map((n: any, i: number) => (
                    <button
                      key={`nom_${i}`}
                      onClick={() => onNavigate?.('medical_vault')}
                      className="w-full text-left rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs hover:border-[#f59e0b]"
                    >
                      <div className="font-semibold text-[#f9a8d4] truncate">{n.file} ↗</div>
                      <p className="mt-0.5 text-[10px] text-[#94a3b8] line-clamp-2">{n.snippet}</p>
                    </button>
                  ))}
                </>
              )}
            </div>
          )}

          {/* Right Kiwix Reader + Browser Bar + Argos Side-by-Side */}
          <div className={isFs
            ? 'fixed inset-0 z-50 bg-[#0b1120] flex flex-col'
            : `${searchRes ? 'lg:col-span-9' : 'lg:col-span-12'} rounded-lg border border-[#334155] bg-[#111827] overflow-hidden flex flex-col`}>
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#334155] bg-[#080e1d] px-3 py-2">
              <div className="flex flex-wrap items-center gap-1.5 text-xs font-semibold">
                <button
                  onClick={() => { try { ifrRef.current?.contentWindow?.history.back(); } catch {} }}
                  className="rounded border border-[#334155] bg-[#111827] p-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
                  title={isEn ? 'Back' : 'Geri'}
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
                <button
                  onClick={() => { try { ifrRef.current?.contentWindow?.history.forward(); } catch {} }}
                  className="rounded border border-[#334155] bg-[#111827] p-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
                  title={isEn ? 'Forward' : 'İleri'}
                >
                  <ArrowRight className="h-3.5 w-3.5" />
                </button>
                <button
                  onClick={() => { try { ifrRef.current?.contentWindow?.location.reload(); } catch {} }}
                  className="rounded border border-[#334155] bg-[#111827] p-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
                  title={isEn ? 'Reload' : 'Yenile'}
                >
                  <RotateCw className="h-3.5 w-3.5" />
                </button>
                <button
                  onClick={() => { goIframe('/kiwix/'); setFrameUrl('/kiwix/'); setFrameTitle(isEn ? 'Kiwix Home' : 'Kiwix Ana Sayfa'); }}
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-[#cbd5e1] hover:border-[#f59e0b]"
                  title={isEn ? 'Kiwix Home' : 'Kiwix Ana Sayfa'}
                >
                  <Home className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Home' : 'Ana Sayfa'}
                </button>
                <span className="hidden sm:inline-block max-w-[200px] truncate font-mono text-[11px] text-[#7bd0ff] px-1">
                  {frameTitle}
                </span>
                <select
                  value={trDir}
                  onChange={(e) => setTrDir(e.target.value as any)}
                  className="rounded border border-[#334155] bg-[#111827] px-1.5 py-1 text-[11px] text-[#7bd0ff]"
                  title={isEn ? 'Translation Direction' : 'TWP Çeviri Yönü'}
                >
                  <option value="en_tr">EN → TR</option>
                  <option value="tr_en">TR → EN</option>
                </select>
                <button
                  onClick={() => translateActiveArticle('orig')}
                  className={`rounded px-2.5 py-1 border ${trMode === 'orig' ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] text-[#cbd5e1]'}`}
                >
                  {isEn ? 'Original Page' : 'Orijinal Sayfa'}
                </button>
                <button
                  onClick={() => translateActiveArticle('side')}
                  className={`rounded px-2.5 py-1 border ${trMode === 'side' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] text-[#cbd5e1]'}`}
                >
                  <Languages className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Side-by-Side EN↔TR' : 'Yan Yana EN↔TR'}
                </button>
                <button
                  onClick={() => translateActiveArticle('tr')}
                  className={`rounded px-2.5 py-1 border ${trMode === 'tr' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#334155] text-[#cbd5e1]'}`}
                >
                  {isEn ? 'Full Translate (Argos)' : 'Tam Türkçe (Argos)'}
                </button>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  onClick={summarizeArticle}
                  className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2.5 py-1 text-xs font-bold text-[#ffc174]"
                >
                  <Bot className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Summarize w/ AI' : 'AI ile Özetle'}
                </button>
                <a
                  href={frameUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-xs text-[#cbd5e1] hover:border-[#38bdf8]"
                  title={isEn ? 'Open in new tab' : 'Yeni sekmede aç'}
                >
                  <ExternalLink className="inline h-3.5 w-3.5" />
                </a>
                <button
                  onClick={() => setIsFs((v) => !v)}
                  className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-xs font-bold text-[#7bd0ff]"
                >
                  {isFs ? <><Minimize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Exit' : 'Küçült'}</> : <><Maximize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Fullscreen' : 'Tam Ekran'}</>}
                </button>
              </div>
            </div>

            {(translating || trErr || (trMode === 'tr' && translatedParas.length > 0)) && (
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#334155] bg-[#0d1527] px-3 py-1.5 text-xs">
                {trErr ? (
                  <span className="text-[#ffb4ab] font-medium">⚠️ {trErr}</span>
                ) : (
                  <span className="font-mono text-[#56e5a9]">
                    {translating
                      ? (isEn ? `⏳ Translating via Argos (${translatedParas.length} blocks)...` : `⏳ Argos CTranslate2 çeviriyor (${translatedParas.length} blok tamamlandı)...`)
                      : (isEn ? `✓ Translated ${translatedParas.length} blocks inline` : `✓ Sayfa içi ${translatedParas.length} blok Türkçeye çevrildi`)}
                  </span>
                )}
                <button onClick={() => translateActiveArticle('orig')} className="rounded border border-[#334155] px-2 py-0.5 text-[11px] text-[#cbd5e1] hover:border-[#f59e0b]">
                  {isEn ? 'Restore Original' : 'Orijinale Dön'}
                </button>
              </div>
            )}

            <div className={`grid flex-1 min-h-0 ${trMode === 'side' ? 'grid-cols-1 lg:grid-cols-2' : 'grid-cols-1'}`}>
              <iframe
                ref={ifrRef}
                src={iframeSrc}
                title="Kiwix Reader"
                onLoad={() => {
                  syncFrameMeta();
                  try {
                    const cw = ifrRef.current?.contentWindow as (Window & { __sigBound?: boolean }) | null;
                    if (cw && !cw.__sigBound) {
                      cw.__sigBound = true;
                      cw.addEventListener('hashchange', syncFrameMeta);
                    }
                    const inner = cw?.document?.getElementById('content_iframe') as (HTMLIFrameElement & { __sigBound?: boolean }) | null;
                    if (inner && !inner.__sigBound) {
                      inner.__sigBound = true;
                      inner.addEventListener('load', syncFrameMeta);
                    }
                  } catch {}
                }}
                className={`${isFs ? 'h-full' : 'h-[720px]'} w-full bg-white`}
              />
              {trMode !== 'orig' && (
                <div className={`${isFs ? 'h-full' : 'h-[720px]'} overflow-y-auto bg-[#0d1322] p-4 space-y-3 border-l border-[#334155]`}>
                  <div className="flex items-center justify-between font-mono text-xs text-[#56e5a9]">
                    <span>
                      {translating
                        ? (isEn ? 'Translating via Argos CTranslate2...' : 'Argos CTranslate2 sayfa içi + yan panel çeviriyor...')
                        : (isEn ? `TWP Translation (${translatedParas.length} blocks)` : `TWP Çeviri (${translatedParas.length} blok • Sayfa içine de işlendi)`)}
                    </span>
                    <button onClick={() => translateActiveArticle('orig')} className="text-[11px] text-[#94a3b8] hover:text-white">{isEn ? 'Close' : 'Kapat'}</button>
                  </div>
                  {trErr && (
                    <div className="rounded border border-[#ffdad6]/40 bg-[#93000a]/40 p-2.5 text-xs text-[#ffb4ab]">{trErr}</div>
                  )}
                  {translatedParas.map((p, idx) => (
                    <div key={idx} className="rounded border border-[#1e293b] bg-[#111827] p-3 text-sm leading-relaxed text-[#e2e8f0]">
                      {trMode === 'side' && <div className="mb-1 text-xs text-[#94a3b8]">{p.orig}</div>}
                      <div>{p.tr}</div>
                    </div>
                  ))}
                  {!translating && !trErr && translatedParas.length === 0 && (
                    <p className="text-xs text-[#94a3b8]">
                      {isEn
                        ? 'Open a Kiwix article on the left, then select a translation mode above — or highlight any text to translate inline.'
                        : 'Önce sol tarafta bir Kiwix makalesi açın, ardından yukarıdan çeviri moduna tıklayın. Metni fareyle seçerseniz de anında TWP çeviri balonu çıkar.'}
                    </p>
                  )}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

