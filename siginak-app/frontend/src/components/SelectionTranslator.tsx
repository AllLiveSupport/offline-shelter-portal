import { useEffect, useRef, useState } from 'react';
import { ArrowLeftRight, Bot, Copy, Languages, Plus, Volume2, X } from 'lucide-react';
import { useLang } from '../i18n';

interface PillPos {
  x: number;
  y: number;
  text: string;
}

function copySafe(text: string): boolean {
  try {
    if (navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(text).catch(() => {});
    }
  } catch {}
  try {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

function guessPair(text: string): { s: string; t: string } {
  if (/[çğıöşüÇĞİÖŞÜ]/.test(text) || /\b(ve|ile|için|bir|nasıl|nedir|neden|deprem|acil|yaralı|suyu)\b/i.test(text)) {
    return { s: 'tr', t: 'en' };
  }
  return { s: 'en', t: 'tr' };
}

export function SelectionTranslator({
  onAskAi,
  onOpenNotes,
}: {
  onAskAi: (prompt: string) => void;
  onOpenNotes?: () => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [pill, setPill] = useState<PillPos | null>(null);
  const [open, setOpen] = useState(false);
  const [srcText, setSrcText] = useState('');
  const [dstText, setDstText] = useState('');
  const [srcLang, setSrcLang] = useState('en');
  const [tgtLang, setTgtLang] = useState('tr');
  const [langs, setLangs] = useState<{ code: string; name: string }[]>([
    { code: 'en', name: 'EN' },
    { code: 'tr', name: 'TR' },
  ]);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [copied, setCopied] = useState(false);
  const [savedNote, setSavedNote] = useState(false);
  const pillRef = useRef<HTMLDivElement>(null);

  const loadLangs = () => {
    fetch('/api/translate/languages')
      .then((r) => (r.ok ? r.json() : null))
      .then((list) => {
        if (Array.isArray(list) && list.length) setLangs(list);
      })
      .catch(() => {});
  };

  useEffect(() => {
    loadLangs();
    window.addEventListener('siginak-refresh', loadLangs);
    return () => window.removeEventListener('siginak-refresh', loadLangs);
  }, []);

  const [trAbortCtrl, setTrAbortCtrl] = useState<AbortController | null>(null);
  const [trProg, setTrProg] = useState('');

  const translateNow = async (txt: string, sL: string, tL: string) => {
    const clean = txt.trim();
    if (!clean) return;
    try { trAbortCtrl?.abort(); } catch {}
    const ac = new AbortController();
    setTrAbortCtrl(ac);
    setBusy(true);
    setErr('');
    setTrProg('');
    setDstText('');
    try {
      const { translateTextChunked } = await import('../utils/chunkTranslate');
      const res = await translateTextChunked({
        text: clean.slice(0, 250000),
        source: sL,
        target: tL,
        maxChunkChars: 2400,
        signal: ac.signal,
        onProgress: (p) => {
          if (ac.signal.aborted) return;
          setDstText(p.translatedSoFar);
          if (p.totalChunks > 1) {
            setTrProg(`${p.doneChunks}/${p.totalChunks}`);
          }
        },
      });
      if (!ac.signal.aborted) {
        setDstText(res.translatedText || '');
      }
    } catch (e: any) {
      if (e?.name !== 'AbortError') {
        setErr(String(e?.message || e || (isEn ? 'Translation service not started yet.' : 'Çeviri servisi hazır değil (Donanımdan veya Ana Komuta’dan başlatın).')));
      }
    } finally {
      setTrAbortCtrl((cur) => (cur === ac ? null : cur));
      if (!ac.signal.aborted) {
        setBusy(false);
        setTrProg('');
      }
    }
  };

  const openModalWithText = (txt: string) => {
    const clean = txt.trim();
    if (!clean) return;
    const pair = guessPair(clean);
    setSrcText(clean);
    setDstText('');
    setSrcLang(pair.s);
    setTgtLang(pair.t);
    setSavedNote(false);
    setPill(null);
    setOpen(true);
    translateNow(clean, pair.s, pair.t);
  };

  useEffect(() => {
    const readSelectionFromDoc = (doc: Document, frameEl?: HTMLIFrameElement | null, nestedFrameEl?: HTMLIFrameElement | null) => {
      try {
        const activeEl = doc.activeElement as HTMLElement | null;
        if (activeEl && (activeEl.tagName === 'INPUT' || activeEl.tagName === 'TEXTAREA')) {
          return;
        }
        const sel = doc.getSelection();
        const txt = (sel?.toString() || '').trim();
        if (txt.length < 2 || txt.length > 250000) {
          return;
        }
        let x = window.innerWidth - 220;
        let y = 76;
        if (sel && sel.rangeCount > 0) {
          const rect = sel.getRangeAt(0).getBoundingClientRect();
          let ox = 0;
          let oy = 0;
          if (frameEl) {
            const fr = frameEl.getBoundingClientRect();
            ox += fr.left;
            oy += fr.top;
          }
          if (nestedFrameEl) {
            const nr = nestedFrameEl.getBoundingClientRect();
            ox += nr.left;
            oy += nr.top;
          }
          if (rect.width > 0 || rect.height > 0) {
            const minX = window.innerWidth >= 768 ? 268 : 16;
            x = Math.min(Math.max(minX, ox + rect.left + rect.width / 2 - 80), window.innerWidth - 210);
            y = Math.min(Math.max(58, oy + rect.bottom + 8), window.innerHeight - 60);
          }
        }
        setPill({ x, y, text: txt });
      } catch {}
    };

    const onMainMouseUp = (ev: MouseEvent) => {
      const targetEl = ev.target as HTMLElement | null;
      if (pillRef.current && pillRef.current.contains(ev.target as Node)) return;
      if (targetEl?.closest('aside, header, nav')) {
        setPill(null);
        return;
      }
      setTimeout(() => {
        const txt = (window.getSelection()?.toString() || '').trim();
        if (txt.length >= 2) {
          readSelectionFromDoc(document);
        } else {
          setPill(null);
        }
      }, 20);
    };

    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.altKey && ev.key.toLowerCase() === 't') {
        const txt = (window.getSelection()?.toString() || '').trim();
        if (txt.length >= 2) {
          ev.preventDefault();
          openModalWithText(txt);
        }
      }
      if (ev.key === 'Escape') {
        setPill(null);
        setOpen(false);
      }
    };

    const bindDoc = (doc: Document | null | undefined, f1?: HTMLIFrameElement | null, f2?: HTMLIFrameElement | null) => {
      if (!doc) return;
      const marked = doc.documentElement as HTMLElement & { __twpBound?: boolean };
      if (!marked || marked.__twpBound) return;
      marked.__twpBound = true;
      doc.addEventListener('mouseup', () => {
        setTimeout(() => {
          const s = (doc.getSelection()?.toString() || '').trim();
          if (s.length >= 2) readSelectionFromDoc(doc, f1, f2);
          else setPill(null);
        }, 25);
      });
    };

    const scanFrames = () => {
      try {
        document.querySelectorAll('iframe').forEach((ifr) => {
          try {
            const cw = ifr.contentWindow;
            if (!cw?.document) return;
            bindDoc(cw.document, ifr, null);
            const inner = cw.document.getElementById('content_iframe') as HTMLIFrameElement | null;
            if (inner?.contentDocument) {
              bindDoc(inner.contentDocument, ifr, inner);
            }
          } catch {}
        });
      } catch {}
    };

    document.addEventListener('mouseup', onMainMouseUp);
    window.addEventListener('keydown', onKeyDown);
    const id = setInterval(scanFrames, 900);
    scanFrames();
    return () => {
      document.removeEventListener('mouseup', onMainMouseUp);
      window.removeEventListener('keydown', onKeyDown);
      clearInterval(id);
    };
  }, []);

  const saveToJournalNote = async () => {
    setErr('');
    try {
      const cur: any = await fetch('/api/journal').then((r) => (r.ok ? r.json() : {})).catch(() => ({}));
      const note = {
        id: Date.now(),
        title: isEn
          ? `Translation Note (${srcLang.toUpperCase()}→${tgtLang.toUpperCase()})`
          : `Çeviri Notu (${srcLang.toUpperCase()}→${tgtLang.toUpperCase()})`,
        content: `${srcText}\n\n—\n${dstText || (isEn ? '(pending)' : '(çeviri bekliyor)')}`,
        pinned: true,
        ts: new Date().toLocaleString(isEn ? 'en-US' : 'tr-TR', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' }),
      };
      const nextStore = {
        tasks: Array.isArray(cur?.tasks) ? cur.tasks : [],
        entries: Array.isArray(cur?.entries) ? cur.entries : [],
        notes: [note, ...(Array.isArray(cur?.notes) ? cur.notes : [])],
      };
      const res = await fetch('/api/journal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(nextStore),
      });
      const j = await res.json().catch(() => ({ ok: false }));
      if (!res.ok || !j?.ok) {
        setErr(j?.error || (isEn ? 'Failed to write note to disk.' : 'Not diske kaydedilemedi.'));
        return;
      }
      try {
        localStorage.setItem('siginak_journal_cache', JSON.stringify({ ...nextStore, updated_at: j.updated_at || Date.now() }));
      } catch {}
      window.dispatchEvent(new CustomEvent('siginak-journal-updated'));
      setSavedNote(true);
    } catch (e: any) {
      setErr(String(e?.message || e || (isEn ? 'Could not save note.' : 'Not kaydedilemedi.')));
    }
  };

  return (
    <>
      {/* TWP Floating Selection Pill */}
      {pill && !open && (
        <div
          ref={pillRef}
          style={{ left: `${pill.x}px`, top: `${pill.y}px` }}
          className="fixed z-50 flex items-center gap-1 rounded-full border border-[#f59e0b] bg-[#080e1d]/95 px-2.5 py-1 text-xs shadow-2xl backdrop-blur"
        >
          <button
            onClick={() => openModalWithText(pill.text)}
            className="flex items-center gap-1.5 font-bold text-[#ffc174] hover:text-white"
            title={isEn ? 'TWP Quick EN↔TR Translate (Alt+T)' : 'TWP Anlık EN↔TR Çeviri (Alt+T)'}
          >
            <Languages className="h-3.5 w-3.5 text-[#38bdf8]" />
            <span>{isEn ? 'Translate (EN↔TR)' : 'Çevir (EN↔TR)'}</span>
          </button>
          <span className="text-[#334155]">|</span>
          <button
            onClick={() => { copySafe(pill.text); setPill(null); }}
            className="text-[#cbd5e1] hover:text-white"
            title={isEn ? 'Copy selection' : 'Seçimi kopyala'}
          >
            <Copy className="h-3.5 w-3.5" />
          </button>
          <button
            onClick={() => setPill(null)}
            className="ml-0.5 text-[#64748b] hover:text-white"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      )}

      {/* TWP Quick Translate Modal */}
      {open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm">
          <div className="w-full max-w-2xl rounded-xl border border-[#334155] bg-[#111827] shadow-2xl overflow-hidden flex flex-col">
            <div className="flex items-center justify-between border-b border-[#334155] bg-[#080e1d] px-4 py-3 text-xs">
              <div className="flex items-center gap-2 font-bold text-[#f8fafc]">
                <Languages className="h-4 w-4 text-[#f59e0b]" />
                <span>{isEn ? 'TWP Instant Selection Translator (Offline Argos)' : 'TWP Anlık Seçim Çevirisi (Çevrimdışı Argos)'}</span>
              </div>
              <button onClick={() => setOpen(false)} className="rounded border border-[#334155] p-1 text-[#94a3b8] hover:text-white">
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="p-4 space-y-3 text-xs">
              {/* Language Switcher */}
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <select value={srcLang} onChange={(e) => setSrcLang(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
                    <option value="auto">{isEn ? 'Auto' : 'Otomatik'}</option>
                    {langs.map((l) => <option key={l.code} value={l.code}>{l.name}</option>)}
                  </select>
                  <button
                    onClick={() => {
                      const ns = tgtLang;
                      const nt = srcLang === 'auto' ? (tgtLang === 'tr' ? 'en' : 'tr') : srcLang;
                      setSrcLang(ns);
                      setTgtLang(nt);
                      const nextSrc = dstText || srcText;
                      setSrcText(nextSrc);
                      translateNow(nextSrc, ns, nt);
                    }}
                    className="rounded border border-[#334155] bg-[#0b1120] p-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
                    title={isEn ? 'Swap languages' : 'Dilleri değiştir'}
                  >
                    <ArrowLeftRight className="h-3.5 w-3.5" />
                  </button>
                  <select value={tgtLang} onChange={(e) => setTgtLang(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#7bd0ff]">
                    {langs.map((l) => <option key={l.code} value={l.code}>{l.name}</option>)}
                  </select>
                </div>
                <button
                  onClick={() => translateNow(srcText, srcLang, tgtLang)}
                  disabled={busy}
                  className="rounded bg-[#f59e0b] px-4 py-1.5 font-bold text-[#0b1120] disabled:opacity-50"
                >
                  {busy ? (isEn ? 'Translating...' : 'Çevriliyor...') : (isEn ? 'Translate Again' : 'Yeniden Çevir')}
                </button>
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                <textarea
                  value={srcText}
                  onChange={(e) => setSrcText(e.target.value)}
                  className="h-56 rounded border border-[#334155] bg-[#0b1120] p-3 text-sm leading-relaxed text-[#e2e8f0]"
                />
                <div className="h-56 overflow-y-auto rounded border border-[#10b981]/30 bg-[#0b1120] p-3 text-sm leading-relaxed text-[#7bd0ff] whitespace-pre-wrap">
                  {err ? <span className="text-[#ffb4ab]">{err}</span> : dstText ? (
                    <>
                      {dstText}
                      {busy && (
                        <div className="mt-2 text-[11px] font-mono text-[#ffc174]">
                          ⏳ {isEn ? `Translating chunks (${trProg || '...'})...` : `Parçalar çevriliyor (${trProg || '...'})...`}
                        </div>
                      )}
                    </>
                  ) : busy ? (
                    isEn ? `Argos CTranslate2 translating${trProg ? ` (${trProg})` : ''}...` : `Argos CTranslate2 çeviriyor${trProg ? ` (${trProg})` : ''}...`
                  ) : '—'}
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                <div className="flex flex-wrap gap-2">
                  <span className="self-center font-mono text-[11px] text-[#94a3b8]">
                    {srcText.length.toLocaleString()} {isEn ? 'chars' : 'karakter'}
                  </span>
                  {busy && trAbortCtrl && (
                    <button
                      onClick={() => {
                        try { trAbortCtrl.abort(); } catch {}
                        setBusy(false);
                        setTrProg('');
                      }}
                      className="rounded border border-[#ffdad6]/40 bg-[#93000a]/60 px-3 py-1.5 font-semibold text-[#ffb4ab]"
                    >
                      {isEn ? 'Stop' : 'Durdur'}
                    </button>
                  )}
                  <button
                    onClick={() => { if (dstText) { copySafe(dstText); setCopied(true); setTimeout(() => setCopied(false), 1400); } }}
                    className="rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]"
                  >
                    <Copy className="inline h-3.5 w-3.5 mr-1" />{copied ? (isEn ? 'Copied ✓' : 'Kopyalandı ✓') : (isEn ? 'Copy Translation' : 'Çeviriyi Kopyala')}
                  </button>
                  <button
                    onClick={() => {
                      try {
                        window.speechSynthesis.cancel();
                        const u = new SpeechSynthesisUtterance(dstText || srcText);
                        u.lang = tgtLang;
                        window.speechSynthesis.speak(u);
                      } catch {}
                    }}
                    className="rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]"
                  >
                    <Volume2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Read Aloud' : 'Sesli Oku'}
                  </button>
                  <button
                    onClick={saveToJournalNote}
                    className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-3 py-1.5 font-semibold text-[#56e5a9]"
                  >
                    <Plus className="inline h-3.5 w-3.5 mr-1" />{savedNote ? (isEn ? 'Added to Notes ✓' : 'Notlara Eklendi ✓') : (isEn ? 'Add to Journal Note' : 'Günlük Notuna Ekle')}
                  </button>
                  {savedNote && onOpenNotes && (
                    <button
                      onClick={() => {
                        setOpen(false);
                        onOpenNotes();
                      }}
                      className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                    >
                      {isEn ? 'Open Notes →' : 'Notları Aç →'}
                    </button>
                  )}
                </div>
                <button
                  onClick={() => {
                    setOpen(false);
                    onAskAi(isEn
                      ? `Explain this text clearly and summarize emergency/technical takeaways:\n\n${srcText}`
                      : `Aşağıdaki metni Türkçe açıkla ve acil/teknik açıdan özetle:\n\n${srcText}`);
                  }}
                  className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-3 py-1.5 font-bold text-[#ffc174]"
                >
                  <Bot className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Ask AI RAG' : 'AI RAG’a Sor'}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

