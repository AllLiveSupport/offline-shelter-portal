import { useEffect, useMemo, useRef, useState } from 'react';
import {
  BookMarked, Bot, Brain, Camera, Check, ChevronDown, ChevronUp, Copy, Cpu, FileText,
  ImagePlus, Languages, MessageSquarePlus, MessagesSquare, Mic, PenLine, Send, Sparkles, Square, Trash2, Volume2, VolumeX, X
} from 'lucide-react';
import { MarkdownView } from '../components/MarkdownView';
import { OfflineVoiceMic } from '../components/OfflineVoiceMic';
import { OfflineTtsButton, speakOfflineTts, stopAllOfflineTts } from '../components/OfflineTtsButton';
import { compressImageToDataUrl } from '../utils/imageUtils';
import { useLang } from '../i18n';
import { AI_PERSONAS, PROMPT_CATEGORIES, type AiPersona, type TacticalPrompt } from '../data/aiTacticalLibrary';
import type { AiConfig, SystemSnapshot } from '../types';

interface RagSrc {
  file: string;
  page: number;
  score: number;
  modes: string[];
  content: string;
  doc_tags?: string;
  ocr_confidence?: number;
  doc_type?: string;
}

interface ChatTurn {
  id: string;
  q: string;
  images?: string[];
  answer: string;
  sources: RagSrc[];
  personaId?: string;
  streaming?: boolean;
}

interface ChatSession {
  id: string;
  title: string;
  personaId: string;
  updatedAt: number;
  turns: ChatTurn[];
}

const LS_SESSIONS_KEY = 'siginak_ai_sessions_v2';

function makeNewSession(personaId = 'commander', lang = 'tr'): ChatSession {
  return {
    id: `chat_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
    title: lang === 'en' ? 'New Tactical Session' : 'Yeni Taktik Sohbet',
    personaId,
    updatedAt: Math.floor(Date.now() / 1000),
    turns: [],
  };
}

export function AiRagWorkspace({
  snap,
  initialSub,
  standaloneSub,
  onSubChange,
  pendingPrompt,
  onClearPending,
  onOpenPdf,
  onRefresh,
}: {
  snap: SystemSnapshot;
  initialSub?: { tab: 'chat' | 'handsfree' | 'hardware'; nonce: number } | null;
  standaloneSub?: 'handsfree';
  onSubChange?: (tab: 'chat' | 'handsfree' | 'hardware') => void;
  pendingPrompt?: string;
  onClearPending: () => void;
  onOpenPdf: (file: string, page: number) => void;
  onRefresh: () => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [sub, setSub] = useState<'chat' | 'handsfree' | 'hardware'>(() => standaloneSub || 'chat');
  useEffect(() => {
    if (standaloneSub) {
      setSub(standaloneSub);
      return;
    }
    if (initialSub?.tab) setSub(initialSub.tab);
  }, [initialSub?.nonce, standaloneSub]);
  const changeSub = (next: 'chat' | 'handsfree' | 'hardware') => {
    setSub(next);
    onSubChange?.(next);
  };
  const [hfAutoSpeak, setHfAutoSpeak] = useState(true);
  const [hfStatus, setHfStatus] = useState('');
  const [hfSpeaking, setHfSpeaking] = useState(false);
  const lastSpokenTurnRef = useRef<string>('');
  const [query, setQuery] = useState('');
  const [useRag, setUseRag] = useState(true);
  const [strictMode, setStrictMode] = useState(false);

  const [sessions, setSessions] = useState<ChatSession[]>(() => {
    try {
      const raw = localStorage.getItem(LS_SESSIONS_KEY);
      const parsed = raw ? JSON.parse(raw) : null;
      if (Array.isArray(parsed) && parsed.length > 0) return parsed;
    } catch {}
    return [makeNewSession('commander', lang)];
  });
  const [activeSessionId, setActiveSessionId] = useState<string>(() => sessions[0]?.id || '');
  const [showSessions, setShowSessions] = useState(false);

  const [personaId, setPersonaId] = useState<string>(() => sessions[0]?.personaId || 'commander');
  const [showPrompts, setShowPrompts] = useState(true);
  const [promptCat, setPromptCat] = useState<string>('radio');
  const [promptSearch, setPromptSearch] = useState('');

  const [activeSources, setActiveSources] = useState<RagSrc[]>([]);
  const [busy, setBusy] = useState(false);
  const [ragHealth, setRagHealth] = useState<any>(null);
  const [trPreview, setTrPreview] = useState<Record<number, string>>({});
  const [cfg, setCfg] = useState<AiConfig>(snap.ai_config);
  const [hwMsg, setHwMsg] = useState('');
  const [rpcProbeMsg, setRpcProbeMsg] = useState<string | null>(null);
  const [rpcProbing, setRpcProbing] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [embedBusy, setEmbedBusy] = useState(false);
  const [voiceRepairing, setVoiceRepairing] = useState(false);
  const [queued, setQueued] = useState<{ q: string; rag: boolean; sessionId: string; personaId: string; replaceTurnId: string; images?: string[] } | null>(null);
  const [pendingImages, setPendingImages] = useState<string[]>([]);
  const [visionHint, setVisionHint] = useState('');
  const imageInputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const abortRef = useRef<AbortController | null>(null);

  const activeSession = useMemo(
    () => sessions.find((s) => s.id === activeSessionId) || sessions[0] || makeNewSession(personaId, lang),
    [sessions, activeSessionId, personaId, lang]
  );
  const turns = activeSession.turns;

  const activePersona: AiPersona = useMemo(
    () => AI_PERSONAS.find((p) => p.id === personaId) || AI_PERSONAS[0],
    [personaId]
  );

  const chatModels = useMemo(
    () => snap.models.filter((m) => !m.is_embedding),
    [snap.models]
  );

  const getModelDomainTag = (fn: string) => {
    const low = fn.toLowerCase();
    if (low.includes('medgemma')) return { icon: '⚕️', label: isEn ? 'Clinical' : 'Klinik Tıp' };
    if (low.includes('txgemma')) return { icon: '🧪', label: isEn ? 'Pharma/Tox' : 'Farmakoloji' };
    if (low.includes('translategemma')) return { icon: '🌐', label: isEn ? '55-Lang' : '55 Dil' };
    if (low.includes('phi-4-mini')) return { icon: '📐', label: isEn ? 'STEM (MIT)' : 'Matematik/Fizik' };
    if (low.includes('coder')) return { icon: '💻', label: isEn ? 'Code/RF' : 'Kod/Elektronik' };
    if (low.includes('14b')) return { icon: '📚', label: isEn ? 'Deep RAG 14B' : 'Derin RAG 14B' };
    if (low.includes('qwen3.5-4b')) return { icon: '👁️', label: isEn ? 'General+VLM' : 'Genel+Görsel' };
    return { icon: '🤖', label: 'GGUF' };
  };

  // Sync sessions to USB disk & localStorage (keep image previews compact in history)
  const persistSessions = (nextList: ChatSession[]) => {
    const cleanList = nextList.slice(0, 35).map((s, sIdx) => ({
      ...s,
      turns: s.turns.map((t, tIdx) => ({
        ...t,
        streaming: false,
        images: sIdx < 3 && tIdx >= Math.max(0, s.turns.length - 4) ? t.images : undefined,
      })),
    }));
    try {
      localStorage.setItem(LS_SESSIONS_KEY, JSON.stringify(cleanList));
    } catch {}
    fetch('/api/ai/sessions', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ sessions: cleanList }),
    }).catch(() => {});
  };

  const loadRagHealth = () => {
    fetch('/api/rag/health').then((r) => r.json()).then(setRagHealth).catch(() => {});
  };

  useEffect(() => {
    loadRagHealth();
    const onRef = () => {
      loadRagHealth();
      setTimeout(loadRagHealth, 1200);
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, []);

  // Load saved AI sessions & RAG health whenever USB root changes or mounts
  useEffect(() => {
    let alive = true;
    loadRagHealth();
    const nonEmb = snap.models.filter((m) => !m.is_embedding);
    if (nonEmb.length > 0 && !nonEmb.some((m) => m.filename === cfg.model)) {
      const m0 = nonEmb[0];
      setCfg((prev) => ({ ...prev, model: m0.filename, gpu_layers: m0.recommended_layers, context_size: m0.recommended_ctx }));
    }
    fetch('/api/ai/sessions')
      .then((r) => r.json())
      .then((j) => {
        if (!alive) return;
        const diskSessions: ChatSession[] = Array.isArray(j?.sessions) ? j.sessions : [];
        if (diskSessions.length > 0) {
          setSessions(diskSessions);
          setActiveSessionId((prev) =>
            diskSessions.some((s) => s.id === prev) ? prev : diskSessions[0].id
          );
          setPersonaId(diskSessions[0].personaId || 'commander');
        }
      })
      .catch(() => {});
    return () => { alive = false; };
  }, [snap.usb_root]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: 'smooth' });
  }, [turns.length, turns[turns.length - 1]?.answer?.length]);

  useEffect(() => {
    if (pendingPrompt) {
      setQuery(pendingPrompt);
      onClearPending();
      const useHybrid = pendingPrompt.length < 400;
      askQuestion(pendingPrompt, useHybrid);
    }
  }, [pendingPrompt]);

  useEffect(() => {
    if (snap.services.ai_ready && queued && !busy) {
      const next = queued;
      setQueued(null);
      askQuestion(next.q, next.rag, next.personaId, next.sessionId, next.replaceTurnId, next.images);
    }
  }, [snap.services.ai_ready, queued, busy]);

  const selectSession = (s: ChatSession) => {
    setActiveSessionId(s.id);
    setPersonaId(s.personaId || 'commander');
    const lastWithSrc = [...s.turns].reverse().find((t) => t.sources?.length > 0);
    setActiveSources(lastWithSrc?.sources || []);
    setTrPreview({});
  };

  const createNewChat = (nextPersonaId = personaId) => {
    const fresh = makeNewSession(nextPersonaId, lang);
    setSessions((prev) => {
      const next = [fresh, ...prev];
      persistSessions(next);
      return next;
    });
    setActiveSessionId(fresh.id);
    setActiveSources([]);
    setTrPreview({});
  };

  const deleteSession = (sid: string) => {
    fetch(`/api/ai/sessions/${encodeURIComponent(sid)}`, { method: 'DELETE' }).catch(() => {});
    setSessions((prev) => {
      const filtered = prev.filter((s) => s.id !== sid);
      const next = filtered.length > 0 ? filtered : [makeNewSession(personaId, lang)];
      if (sid === activeSessionId) {
        setActiveSessionId(next[0].id);
        setActiveSources([]);
      }
      persistSessions(next);
      return next;
    });
  };

  const stopGeneration = () => {
    setQueued(null);
    try { abortRef.current?.abort(); } catch {}
  };

  const handleImageFiles = async (files: FileList | File[] | null) => {
    if (!files) return;
    setVisionHint('');
    const list = Array.from(files).slice(0, Math.max(0, 4 - pendingImages.length));
    const added: string[] = [];
    for (const f of list) {
      if (!f.type.startsWith('image/')) continue;
      try {
        const url = await compressImageToDataUrl(f);
        if (url.startsWith('data:image/')) added.push(url);
      } catch {}
    }
    if (added.length > 0) {
      setPendingImages((prev) => [...prev, ...added].slice(0, 4));
    }
  };

  const askQuestion = async (
    qText = query,
    withRag = useRag,
    overridePersonaId = personaId,
    overrideSessionId = activeSession.id,
    replaceTurnId?: string,
    overrideImages?: string[]
  ) => {
    const useImgs = overrideImages !== undefined ? overrideImages : pendingImages;
    const clean =
      qText.trim() ||
      (useImgs.length > 0
        ? (isEn
            ? 'Analyze this image carefully, read visible text/labels, and explain safety precautions.'
            : 'Bu görseli incele, üzerindeki yazıları/etiketleri oku ve dikkat edilecek güvenlik adımlarını anlat.')
        : '');
    if (!clean || busy) return;
    setBusy(true);
    setQuery('');
    setPendingImages([]);
    setVisionHint('');
    setTrPreview({});

    const targetPersona = AI_PERSONAS.find((p) => p.id === overridePersonaId) || activePersona;
    const curSessionObj = sessions.find((s) => s.id === overrideSessionId) || activeSession;

    // Collect full prior turn history (excluding unanswered/error placeholder turns)
    const priorHistory: { role: 'user' | 'assistant'; content: string }[] = [];
    for (const t of curSessionObj.turns) {
      if (!t.q.trim()) continue;
      if (t.answer.startsWith('⏳ **AI') || t.answer.startsWith('Yapay zeka modeli başlatılmadı')) continue;
      priorHistory.push({ role: 'user', content: t.q });
      if (t.answer.trim()) {
        priorHistory.push({ role: 'assistant', content: t.answer });
      }
    }

    const turnId = `t_${Date.now()}`;
    const initTurn: ChatTurn = {
      id: turnId,
      q: clean,
      images: useImgs.length > 0 ? useImgs : undefined,
      answer: '',
      sources: [],
      personaId: targetPersona.id,
      streaming: true,
    };

    const sessionTitle =
      curSessionObj.turns.length === 0
        ? clean.slice(0, 44) + (clean.length > 44 ? '…' : '')
        : curSessionObj.title;

    const updateSessionTurns = (
      fn: (turnsList: ChatTurn[]) => ChatTurn[],
      doPersist = false
    ) => {
      setSessions((prev) => {
        const idx = prev.findIndex((s) => s.id === curSessionObj.id);
        const updatedList =
          idx >= 0
            ? prev.map((s) =>
                s.id === curSessionObj.id
                  ? {
                      ...s,
                      title: s.turns.length === 0 ? sessionTitle : s.title,
                      personaId: targetPersona.id,
                      updatedAt: Math.floor(Date.now() / 1000),
                      turns: fn(s.turns),
                    }
                  : s
              )
            : [
                {
                  ...curSessionObj,
                  title: sessionTitle,
                  personaId: targetPersona.id,
                  updatedAt: Math.floor(Date.now() / 1000),
                  turns: fn([]),
                },
                ...prev,
              ];
        if (doPersist) persistSessions(updatedList);
        return updatedList;
      });
    };

    updateSessionTurns((prev) => {
      const filtered = replaceTurnId ? prev.filter((t) => t.id !== replaceTurnId) : prev;
      return [...filtered, initTurn];
    });
    const patchTurn = (updater: (t: ChatTurn) => ChatTurn, doPersist = false) => {
      updateSessionTurns((prev) => prev.map((t) => (t.id === turnId ? updater(t) : t)), doPersist);
    };

    const ac = new AbortController();
    abortRef.current = ac;
    let gotSources: RagSrc[] = [];
    let aiOff = false;
    let gotErrMsg = '';
    let tokenBuf = '';
    let rafId: number | null = null;
    const flushTokenBuf = () => {
      rafId = null;
      if (!tokenBuf) return;
      const chunk = tokenBuf;
      tokenBuf = '';
      patchTurn((t) => ({ ...t, answer: t.answer + chunk }));
    };

    try {
      const res = await fetch('/api/ai/chat-stream', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        signal: ac.signal,
        body: JSON.stringify({
          query: clean,
          history: priorHistory,
          persona_system: isEn ? targetPersona.systemEn : targetPersona.systemTr,
          use_rag: strictMode ? true : withRag,
          strict_source: strictMode,
          images: useImgs.length > 0 ? useImgs : undefined,
          lang,
          max_tokens: 2048,
          temperature: strictMode ? 0.05 : targetPersona.temperature,
        }),
      });

      if (!res.ok || !res.body) {
        const msg = await res.text().catch(() => '');
        patchTurn(
          (t) => ({
            ...t,
            streaming: false,
            answer: isEn
              ? `Chat engine error (${res.status}). ${msg.slice(0, 120)}`
              : `Sohbet motoru hatası (${res.status}). ${msg.slice(0, 120)}`,
          }),
          true
        );
      } else {
        const reader = res.body.getReader();
        const dec = new TextDecoder();
        let buf = '';
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          buf += dec.decode(value, { stream: true });
          const lines = buf.split('\n');
          buf = lines.pop() || '';
          for (const ln of lines) {
            if (!ln.startsWith('data:')) continue;
            try {
              const ev = JSON.parse(ln.slice(5));
              if (ev.type === 'sources') {
                gotSources = ev.sources || [];
                if (gotSources.length > 0) setActiveSources(gotSources);
                patchTurn((t) => ({ ...t, sources: gotSources }));
              } else if (ev.type === 'token' && ev.text) {
                tokenBuf += ev.text;
                if (rafId === null) {
                  rafId = requestAnimationFrame(flushTokenBuf);
                }
              } else if (ev.type === 'info' && ev.error === 'AI_OFFLINE') {
                aiOff = true;
              } else if (ev.type === 'vision_warning' && ev.message) {
                setVisionHint(String(ev.message));
              } else if (ev.type === 'error') {
                gotErrMsg = String(ev.error || (isEn ? 'AI response error' : 'AI yanıt hatası'));
              }
            } catch {}
          }
        }
        if (rafId !== null) {
          cancelAnimationFrame(rafId);
          rafId = null;
        }
        if (tokenBuf) {
          const tail = tokenBuf;
          tokenBuf = '';
          patchTurn((t) => ({ ...t, answer: t.answer + tail }));
        }

        if (aiOff) {
          if (snap.services.ai) {
            setQueued({ q: clean, rag: withRag, sessionId: curSessionObj.id, personaId: targetPersona.id, replaceTurnId: turnId, images: useImgs.length > 0 ? useImgs : undefined });
          }
          const headerNote = snap.services.ai
            ? (isEn
                ? `⏳ **AI Model is loading** (\`${snap.services.active_ai_model || ''}\`) — response is queued and will auto-generate in seconds:\n\n`
                : `⏳ **AI modeli şu anda yükleniyor** (\`${snap.services.active_ai_model || ''}\`) — sorunuz ve bağlam sıraya alındı, model hazır olur olmaz yanıt OTOMATİK üretilecek:\n\n`)
            : (isEn
                ? '📄 **AI Model is currently stopped** — click **"Quick Start AI"** above for live multi-turn analysis. Below are matching PDF handbook passages:\n\n'
                : '📄 **AI modeli kapalı** — Kişilikli ve bağlam hafızalı yapay zeka için üstten **"Hızlı AI Başlat"** butonuna basın. Kılavuzlardan eşleşen bölümler:\n\n');
          const digest = gotSources.length
            ? gotSources
                .map((s, idx) => `### ${idx + 1}. ${s.file.split('/').pop()} (s.${s.page})\n${s.content.slice(0, 360).trim()}...`)
                .join('\n\n')
            : (withRag
                ? (isEn ? 'No direct PDF passages matched.' : 'Doğrudan eşleşen PDF pasajı bulunamadı.')
                : (isEn ? 'Start an AI model to chat directly.' : 'Doğrudan sohbet için bir AI modeli başlatın.'));
          patchTurn((t) => ({ ...t, answer: headerNote + digest, streaming: false }), true);
        } else if (gotErrMsg) {
          patchTurn((t) => ({ ...t, answer: (t.answer ? t.answer + '\n\n' : '') + `⚠️ ${gotErrMsg}`, streaming: false }), true);
        } else {
          patchTurn((t) => ({ ...t, streaming: false }), true);
        }
      }
    } catch (e: any) {
      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      if (tokenBuf) {
        const tail = tokenBuf;
        tokenBuf = '';
        patchTurn((t) => ({ ...t, answer: t.answer + tail }));
      }
      if (e?.name === 'AbortError') {
        patchTurn(
          (t) => ({
            ...t,
            streaming: false,
            answer: t.answer
              ? `${t.answer}\n\n*(${isEn ? 'Stopped by user' : 'Yanıt kullanıcı tarafından durduruldu'})*`
              : `*(${isEn ? 'Stopped' : 'Durduruldu'})*`,
          }),
          true
        );
      } else {
        patchTurn(
          (t) => ({
            ...t,
            streaming: false,
            answer: isEn
              ? `Request error: \`${String(e?.message || e)}\`. Check AI status in Model & Hardware.`
              : `İstek hatası: \`${String(e?.message || e)}\`. Donanım sekmesinden AI durumunu kontrol edin.`,
          }),
          true
        );
      }
    } finally {
      abortRef.current = null;
      setBusy(false);
    }
  };

  useEffect(() => {
    if (sub !== 'handsfree' || !hfAutoSpeak || busy) return;
    const last = turns[turns.length - 1];
    if (!last || last.streaming || !last.answer || lastSpokenTurnRef.current === last.id) return;
    lastSpokenTurnRef.current = last.id;
    setHfStatus(isEn ? 'Speaking answer via Piper TTS...' : 'Yanıt Piper TTS ile seslendiriliyor...');
    void speakOfflineTts(last.answer, lang, {
      onStart: () => setHfSpeaking(true),
      onEnd: () => {
        setHfSpeaking(false);
        setHfStatus('');
      },
      onError: () => {
        setHfSpeaking(false);
        setHfStatus('');
      },
    });
  }, [turns, busy, sub, hfAutoSpeak, lang]);

  const applyPromptItem = (item: TacticalPrompt, autoSend: boolean) => {
    const text = isEn ? item.promptEn : item.promptTr;
    const nextPersona = item.personaId || personaId;
    setPersonaId(nextPersona);
    if (autoSend && !busy) {
      askQuestion(text, useRag, nextPersona, activeSession.id);
    } else {
      setQuery(text);
      setTimeout(() => inputRef.current?.focus(), 40);
    }
  };

  const translateSource = async (idx: number, text: string) => {
    const r = await fetch('/api/translate/translate', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ q: text, source: 'auto', target: isEn ? 'en' : 'tr' }),
    });
    const j = await r.json();
    setTrPreview((prev) => ({ ...prev, [idx]: j.translatedText || '' }));
  };

  const applyAiConfig = async (nextCfg: AiConfig = cfg) => {
    setHwMsg(isEn ? 'Loading model (Hot-Swap)...' : 'Model yükleniyor (Hot-Swap)...');
    const r = await fetch('/api/ai/switch', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(nextCfg),
    });
    const j = await r.json();
    setHwMsg(j.ok
      ? `${isEn ? 'Started' : 'Başlatıldı'}: ${nextCfg.model}`
      : `${isEn ? 'Error' : 'Hata'}: ${j.error}`);
    onRefresh();
  };

  const copyText = (id: string, txt: string) => {
    navigator.clipboard?.writeText(txt);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  const visiblePrompts = useMemo(() => {
    const sq = promptSearch.trim().toLowerCase();
    if (sq) {
      const hits: TacticalPrompt[] = [];
      for (const cat of PROMPT_CATEGORIES) {
        for (const pr of cat.prompts) {
          const hay = `${pr.titleTr} ${pr.titleEn} ${pr.promptTr} ${pr.promptEn} ${pr.tags.join(' ')}`.toLowerCase();
          if (hay.includes(sq)) hits.push(pr);
        }
      }
      return hits;
    }
    return PROMPT_CATEGORIES.find((c) => c.id === promptCat)?.prompts || [];
  }, [promptCat, promptSearch]);

  const approxTokens = useMemo(() => {
    const totalChars = turns.reduce((acc, t) => acc + t.q.length + t.answer.length, 0);
    return Math.round(totalChars / 3.5);
  }, [turns]);

  return (
    <div className="space-y-3">
      {/* Top Status & Mode Bar */}
      <div className="tactical-panel flex flex-wrap items-center justify-between gap-2 rounded-xl p-3">
        <div className="flex flex-wrap items-center gap-2 text-xs font-mono">
          <span className={`rounded-md border px-2.5 py-1 flex items-center gap-1.5 ${
            snap.services.ai_ready
              ? 'border-[#10b981]/50 bg-[#10b981]/10 text-[#56e5a9]'
              : snap.services.ai
                ? 'border-[#38bdf8]/50 bg-[#38bdf8]/10 text-[#7bd0ff]'
                : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'
          }`}>
            <span className={`h-2 w-2 rounded-full ${snap.services.ai_ready ? 'bg-[#10b981]' : snap.services.ai ? 'bg-[#38bdf8] animate-ping' : 'bg-[#f59e0b]'}`} />
            {snap.services.ai_ready
              ? `${isEn ? 'AI READY' : 'AI HAZIR'}: ${snap.services.active_ai_model}`
              : snap.services.ai
                ? `${isEn ? 'LOADING' : 'YÜKLENİYOR'}: ${snap.services.active_ai_model || ''}`
                : (isEn ? 'AI STOPPED' : 'AI MODEL KAPALI')}
          </span>
          {!snap.services.ai && (() => {
            const firstChat = snap.models.find((m) => !m.is_embedding);
            if (!firstChat) return null;
            const recMode = snap.hardware?.recommended_mode || 'vulkan';
            const recLayers = recMode === 'cpu' ? 0 : firstChat.recommended_layers;
            return (
              <button
                onClick={() => applyAiConfig({ ...cfg, model: firstChat.filename, gpu_layers: recLayers, context_size: firstChat.recommended_ctx, mode: recMode, use_bge_m3: false })}
                className="rounded-md bg-[#f59e0b] px-3 py-1 font-sans text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
              >
                ⚡ {isEn ? `Quick Start AI (${firstChat.filename.slice(0, 18)})` : `Hızlı AI Başlat (${firstChat.filename.slice(0, 20)})`}
              </button>
            );
          })()}
          <span className="rounded-md border border-[#334155] bg-[#080d1a] px-2.5 py-1 text-[#ffc174]" title={isEn ? 'Active Multi-Turn Conversation Memory' : 'Aktif Çok Turlu Bağlam Hafızası'}>
            <Brain className="inline h-3.5 w-3.5 mr-1 text-[#f59e0b]" />
            {isEn ? `Memory: ${turns.length * 2} msgs (~${approxTokens} tok)` : `Hafıza: ${turns.length * 2} mesaj (~${approxTokens} tok)`}
          </span>
          {ragHealth && (
            <span className="rounded-md border border-[#334155] bg-[#080d1a] px-2.5 py-1 text-[#7bd0ff]">
              RAG{ragHealth.schema_version >= 3 ? ` v${ragHealth.schema_version}` : ''}: {ragHealth.files} {isEn ? 'files' : 'dosya'} • {ragHealth.chunks} {isEn ? 'chunks' : 'parça'}
            </span>
          )}
          <span
            className={`rounded-md border px-2.5 py-1 ${
              snap.services.has_mmproj
                ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#6ee7b7]'
                : 'border-[#334155] bg-[#080d1a] text-[#94a3b8]'
            }`}
            title={
              snap.services.active_mmproj_file ||
              (isEn ? 'Install mmproj-Q8_0.gguf in Setup to enable Vision' : 'Görsel analiz için Kurulumdan mmproj-Q8_0.gguf yükleyin')
            }
          >
            👁️ {snap.services.has_mmproj
              ? (isEn ? 'Vision mmproj Ready' : 'Vizyon (mmproj) Hazır')
              : (isEn ? 'No Vision mmproj' : 'mmproj Eksik')}
          </span>
          <span
            className={`rounded-md border px-2.5 py-1 ${
              snap.services.has_whisper
                ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#6ee7b7]'
                : 'border-[#334155] bg-[#080d1a] text-[#94a3b8]'
            }`}
            title={
              snap.services.active_whisper_file ||
              (isEn ? 'Install ggml-small-q5_1.bin in Setup for offline dictation' : 'Sesli dikte için Kurulumdan ggml-small-q5_1.bin yükleyin')
            }
          >
            🎤 {snap.services.has_whisper
              ? (isEn ? 'Whisper STT Ready' : 'Whisper STT Hazır')
              : (isEn ? 'No Whisper STT' : 'Whisper Eksik')}
          </span>
          <span
            className={`rounded-md border px-2.5 py-1 ${
              snap.services.has_tts
                ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#6ee7b7]'
                : 'border-[#334155] bg-[#080d1a] text-[#94a3b8]'
            }`}
            title={
              (snap.services.active_tts_voices || []).join(', ') ||
              (isEn ? 'Install Piper TR/EN voice in Setup for offline TTS' : 'Sesli okuma için Kurulumdan Piper TR/EN ses paketi yükleyin')
            }
          >
            🔊 {snap.services.has_tts
              ? (isEn ? 'Piper TTS Ready' : 'Piper TTS Hazır')
              : (isEn ? 'No TTS' : 'TTS Eksik')}
          </span>
        </div>
        {!standaloneSub && (
          <div className="flex flex-wrap gap-2 text-xs font-semibold">
            <button
              onClick={() => changeSub('chat')}
              className={`rounded-md border px-3 py-1.5 transition ${sub === 'chat' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              <Bot className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Tactical AI + Memory' : 'Bağlamlı AI + RAG Sohbet'}
            </button>
            <button
              onClick={() => changeSub('handsfree')}
              className={`rounded-md border px-3 py-1.5 transition ${sub === 'handsfree' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              <Mic className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Hands-Free Voice Mode' : 'Eller Serbest Sesli Mod'}
            </button>
            <button
              onClick={() => changeSub('hardware')}
              className={`rounded-md border px-3 py-1.5 transition ${sub === 'hardware' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              <Cpu className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Model & Hardware' : 'Model & Donanım'}
            </button>
          </div>
        )}
      </div>

      {sub === 'handsfree' ? (
        <div className="tactical-panel rounded-2xl p-6 space-y-5 text-center max-w-3xl mx-auto">
          <div className="space-y-1">
            <h2 className="text-xl font-black text-[#ffc174]">
              {isEn ? 'Hands-Free Field Voice Assistant (Whisper + Qwen + Piper)' : 'Eller Serbest Sesli Saha Asistanı (Whisper + KoboldCpp + Piper TTS)'}
            </h2>
            <p className="text-xs text-[#cbd5e1]">
              {isEn
                ? 'Designed for gloved, wet, muddy hands or elderly users: tap the large mic button once to ask, hear spoken AI guidance offline.'
                : 'Eldivenli, çamurlu el kullanımı ve görme kolaylığı için büyük dokunmatik mod: mikrofon butonuna basıp konuşun, yanıtı yüksek sesle dinleyin.'}
            </p>
          </div>

          <div className="flex flex-wrap items-center justify-center gap-3 text-xs">
            <label className="flex items-center gap-2 rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#e2e8f0] cursor-pointer">
              <input type="checkbox" checked={hfAutoSpeak} onChange={(e) => setHfAutoSpeak(e.target.checked)} className="accent-[#10b981]" />
              {isEn ? 'Auto-Read Reply Aloud (Piper TTS)' : 'Yanıtı Otomatik Seslendir (Piper TTS)'}
            </label>
            <label className="flex items-center gap-2 rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#e2e8f0] cursor-pointer">
              <input type="checkbox" checked={useRag} onChange={(e) => setUseRag(e.target.checked)} className="accent-[#f59e0b]" />
              {isEn ? 'Include AFAD/Medical PDF RAG' : 'AFAD & Sağlık PDF Kaynaklarını Kullan'}
            </label>
            {hfSpeaking && (
              <button
                type="button"
                onClick={() => { stopAllOfflineTts(); setHfSpeaking(false); setHfStatus(''); }}
                className="rounded-lg bg-[#dc2626] px-4 py-2 font-bold text-white"
              >
                <VolumeX className="inline h-4 w-4 mr-1" />{isEn ? 'Stop Speaking' : 'Sesi Durdur'}
              </button>
            )}
          </div>

          <div className="flex justify-center py-2">
            <div className="w-full max-w-xl rounded-2xl border-2 border-[#f59e0b]/60 bg-[#0b1120] p-6 flex flex-col items-center gap-4 shadow-2xl">
              <OfflineVoiceMic
                isEn={isEn}
                hasWhisper={snap.services.has_whisper}
                aiAlive={snap.services.ai}
                language={lang}
                promptHint="Acil durum afet yardım su ilk yardım sığınak telsiz"
                className="w-full justify-center"
                onTranscript={(txt) => {
                  setHfStatus(isEn ? 'Thinking...' : 'Yanıt üretiliyor...');
                  void askQuestion(txt, useRag, personaId, activeSession.id, undefined, []);
                }}
              />
              <div className="text-sm font-bold text-[#7bd0ff]">
                {busy
                  ? (isEn ? 'AI Assistant Generating Answer...' : '⏳ Yapay Zeka Yanıt Hazırlıyor...')
                  : hfStatus
                    ? hfStatus
                    : (isEn ? 'Tap Microphone -> Speak -> Tap Stop to Send' : 'Konuşmak İçin Mikrofon Düğmesine Basın (Tekrar Basınca Gönderir)')}
              </div>
              {(!snap.services.has_whisper || !snap.services.has_tts) && (
                <div className="w-full rounded-lg border border-[#f59e0b]/45 bg-[#78350f]/20 px-3.5 py-2.5 text-xs text-[#fcd34d] flex flex-wrap items-center justify-between gap-2 text-left">
                  <span>
                    {isEn
                      ? 'Offline Whisper STT (ggml-small-q5_1.bin) or Piper TTS voice missing on this disk.'
                      : 'Bu diskte Whisper ses algılama (ggml-small-q5_1.bin) veya Piper sesli okuma paketi eksik.'}
                  </span>
                  <button
                    type="button"
                    disabled={voiceRepairing}
                    onClick={async () => {
                      setVoiceRepairing(true);
                      try {
                        const r = await fetch('/api/disk/repair-missing', {
                          method: 'POST',
                          headers: { 'Content-Type': 'application/json' },
                          body: JSON.stringify({ include_kit: false }),
                        });
                        const j = await r.json();
                        setHfStatus(
                          j?.started?.length
                            ? (isEn ? `Installing voice & core engines (${j.started.length})...` : `Ses & temel motorlar indiriliyor (${j.started.length})...`)
                            : (isEn ? 'Engine check finished — please wait if already downloading.' : 'Motor kontrolü tamamlandı; aktif indirme varsa kısa süre sonra hazır olur.')
                        );
                        onRefresh();
                      } catch {
                        setHfStatus(isEn ? 'Could not trigger auto-install.' : 'Otomatik kurulum başlatılamadı.');
                      }
                      setVoiceRepairing(false);
                    }}
                    className="rounded-md bg-[#f59e0b] px-3 py-1.5 text-[11px] font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
                  >
                    {voiceRepairing
                      ? (isEn ? 'Starting...' : 'Başlatılıyor...')
                      : (isEn ? 'Install Whisper + Piper Now' : 'Whisper + Piper Eksiklerini Kur')}
                  </button>
                </div>
              )}
            </div>
          </div>

          {turns.length > 0 && (() => {
            const last = turns[turns.length - 1];
            return (
              <div className="rounded-xl border border-[#334155] bg-[#0b1120] p-5 text-left space-y-3">
                <div className="text-sm font-bold text-[#ffc174] whitespace-pre-wrap">🙋 {last.q}</div>
                <div className="text-base leading-relaxed text-[#f8fafc]">
                  <MarkdownView
                    content={last.answer || (last.streaming ? (isEn ? '_Generating response..._' : '_Yanıt oluşturuluyor..._') : '')}
                    lang={lang}
                    onOpenPdf={onOpenPdf}
                  />
                </div>
                {last.answer && (
                  <div className="pt-2 flex flex-wrap items-center gap-2">
                    <OfflineTtsButton text={last.answer} isEn={isEn} compact={false} labelTr="Tekrar Sesli Oku" labelEn="Read Reply Again" />
                  </div>
                )}
              </div>
            );
          })()}
        </div>
      ) : sub === 'chat' ? (
        <div className="space-y-3">
          {/* AI Persona Selector + Session Switcher */}
          <div className="tactical-panel rounded-xl p-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-[11px] font-bold uppercase tracking-wider text-[#94a3b8] mr-1">
                  {isEn ? 'AI Persona:' : 'AI Kişiliği:'}
                </span>
                {AI_PERSONAS.map((p) => {
                  const active = p.id === personaId;
                  return (
                    <button
                      key={p.id}
                      onClick={() => setPersonaId(p.id)}
                      title={isEn ? p.descEn : p.descTr}
                      className={`rounded-lg border px-2.5 py-1 text-xs font-semibold transition ${
                        active
                          ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]'
                          : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'
                      }`}
                    >
                      <span className="mr-1">{p.icon}</span>
                      {isEn ? p.nameEn : p.nameTr}
                    </button>
                  );
                })}
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  onClick={() => createNewChat(personaId)}
                  className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2.5 py-1 text-xs font-bold text-[#56e5a9] hover:bg-[#10b981] hover:text-[#0b1120]"
                >
                  <MessageSquarePlus className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'New Chat' : 'Yeni Sohbet'}
                </button>
                <button
                  onClick={() => setShowSessions((v) => !v)}
                  className={`rounded border px-2.5 py-1 text-xs font-semibold ${showSessions ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
                >
                  <MessagesSquare className="inline h-3.5 w-3.5 mr-1" />
                  {isEn ? `Sessions (${sessions.length})` : `Sohbet Geçmişi (${sessions.length})`}
                </button>
              </div>
            </div>

            {chatModels.length > 1 && (
              <div className="flex flex-wrap items-center gap-1.5 border-t border-[#1e293b] pt-2 text-[11px]">
                <span className="font-bold uppercase tracking-wider text-[#94a3b8]">
                  {isEn ? 'Model Hot-Swap:' : 'Alan Modeli (Hot-Swap):'}
                </span>
                {chatModels.map((m) => {
                  const isAct = snap.services.active_ai_model === m.filename;
                  const tag = getModelDomainTag(m.filename);
                  return (
                    <button
                      key={m.filename}
                      type="button"
                      onClick={() => {
                        const n = { ...cfg, model: m.filename, gpu_layers: m.recommended_layers, context_size: m.recommended_ctx };
                        setCfg(n);
                        applyAiConfig(n);
                      }}
                      title={`${m.filename} (${m.size_gb} GB)`}
                      className={`rounded border px-2 py-0.5 font-mono transition ${
                        isAct
                          ? 'border-[#10b981] bg-[#10b981]/20 text-[#6ee7b7] font-bold'
                          : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#f59e0b]'
                      }`}
                    >
                      {tag.icon} {tag.label} · {m.filename.replace(/\.gguf$/i, '').slice(0, 18)}
                    </button>
                  );
                })}
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#94a3b8] border-t border-[#1e293b] pt-2">
              <span>
                <b className="text-[#ffc174]">{activePersona.icon} {isEn ? activePersona.nameEn : activePersona.nameTr}</b>:{' '}
                {isEn ? activePersona.descEn : activePersona.descTr}
              </span>
              <span className="font-mono text-[10px] text-[#38bdf8]">
                USB: SIGINAK_DURUM/ai_sohbet_gecmisi.json
              </span>
            </div>

            {showSessions && (
              <div className="flex flex-wrap gap-2 border-t border-[#1e293b] pt-2.5 max-h-40 overflow-y-auto">
                {sessions.map((s) => {
                  const isAct = s.id === activeSession.id;
                  const pObj = AI_PERSONAS.find((p) => p.id === s.personaId);
                  return (
                    <div
                      key={s.id}
                      className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs ${
                        isAct ? 'border-[#f59e0b] bg-[#f59e0b]/15 text-[#ffc174]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                      }`}
                    >
                      <button onClick={() => selectSession(s)} className="text-left max-w-[200px] truncate font-medium">
                        {pObj?.icon || '💬'} {s.title} <span className="font-mono text-[10px] text-[#94a3b8]">({s.turns.length})</span>
                      </button>
                      <button
                        onClick={() => deleteSession(s.id)}
                        className="text-[#64748b] hover:text-[#ffb4ab]"
                        title={isEn ? 'Delete chat' : 'Sohbeti sil'}
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
            {/* Main Stateful Chat Panel */}
            <div className="tactical-panel rounded-xl p-4 lg:col-span-8 flex flex-col justify-between min-h-[640px]">
              <div className="space-y-3 flex-1 flex flex-col min-h-0">
                {(!snap.runtime?.has_kobold_bin || !snap.runtime?.has_python_bin) && (
                  <div className="rounded-lg border border-[#f59e0b]/50 bg-[#f59e0b]/15 px-3 py-2 text-xs text-[#ffc174] flex flex-wrap items-center justify-between gap-2">
                    <span>
                      {isEn
                        ? `Missing offline AI/RAG engines (${[!snap.runtime?.has_kobold_bin && 'KoboldCpp', !snap.runtime?.has_python_bin && 'Python+PyMuPDF'].filter(Boolean).join(', ')}). Click to install without touching existing models/PDFs.`
                        : `Eksik AI/RAG motoru tespit edildi (${[!snap.runtime?.has_kobold_bin && 'KoboldCpp', !snap.runtime?.has_python_bin && 'Taşınabilir Python'].filter(Boolean).join(', ')}). Mevcut model ve PDF'ler korunarak hemen kurulabilir.`}
                    </span>
                    <button
                      onClick={() => fetch('/api/disk/repair-missing', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' }).then(() => onRefresh())}
                      className="rounded bg-[#f59e0b] px-2.5 py-1 text-[11px] font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                    >
                      {isEn ? 'Install Missing Engines' : 'Eksikleri Kur'}
                    </button>
                  </div>
                )}
                {snap.services.ai && !snap.services.ai_ready && (
                  <div className="rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-3 py-2 text-xs text-[#7bd0ff]">
                    ⏳ <b>{snap.services.active_ai_model}</b> {isEn ? 'loading into GPU/RAM (~30–75s). PDF RAG search works immediately meanwhile.' : 'GPU/RAM\'a yükleniyor (~30–75 sn). Beklerken PDF araması yine anında çalışır.'}
                    {snap.services.ai_log_tail && <div className="mt-1 truncate font-mono text-[10px] text-[#94a3b8]">{snap.services.ai_log_tail}</div>}
                  </div>
                )}

                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-2">
                  <div className="flex flex-wrap items-center gap-3">
                    <label className="flex items-center gap-2 text-xs font-semibold text-[#e2e8f0] cursor-pointer">
                      <input
                        type="checkbox"
                        checked={useRag || strictMode}
                        onChange={(e) => {
                          setUseRag(e.target.checked);
                          if (!e.target.checked) setStrictMode(false);
                        }}
                        className="h-4 w-4 accent-[#f59e0b]"
                      />
                      <span>{isEn ? 'PDF Hybrid RAG (FTS5 + bge-m3 + Memory)' : 'PDF Hibrit RAG + Çok Turlu Bağlam Hafızası'}</span>
                    </label>
                    <label
                      className={`flex items-center gap-1.5 rounded-md border px-2 py-0.5 text-[11px] font-semibold cursor-pointer transition ${
                        strictMode
                          ? 'border-[#10b981] bg-[#10b981]/15 text-[#6ee7b7]'
                          : 'border-[#334155] bg-[#0b1120] text-[#94a3b8] hover:border-[#10b981]/50'
                      }`}
                      title={
                        isEn
                          ? 'Anti-Hallucination Strict Mode: answer ONLY from indexed local documents; return "Not found in local documents" if unverified.'
                          : 'Halüsinasyon Önleyici Sıkı Kaynak Modu: yalnızca indekslenmiş yerel belgelerden cevapla; kaynakta yoksa "Yerel belgelerde bulunamadı" dön.'
                      }
                    >
                      <input
                        type="checkbox"
                        checked={strictMode}
                        onChange={(e) => {
                          setStrictMode(e.target.checked);
                          if (e.target.checked) setUseRag(true);
                        }}
                        className="h-3.5 w-3.5 accent-[#10b981]"
                      />
                      <span>{isEn ? 'Strict Source Mode' : 'Sıkı Kaynak Modu'}</span>
                    </label>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => setShowPrompts((v) => !v)}
                      className={`rounded border px-2.5 py-0.5 text-[11px] font-semibold ${showPrompts ? 'border-[#f59e0b] bg-[#f59e0b]/15 text-[#ffc174]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
                    >
                      <BookMarked className="inline h-3 w-3 mr-1" />
                      {isEn ? 'Tactical Prompt Library' : 'Taktik Prompt Kitaplığı'}
                      {showPrompts ? <ChevronUp className="inline h-3 w-3 ml-1" /> : <ChevronDown className="inline h-3 w-3 ml-1" />}
                    </button>
                    {ragHealth && ragHealth.vectors === 0 && (
                      <button
                        disabled={embedBusy}
                        onClick={async () => {
                          setEmbedBusy(true);
                          try {
                            await fetch('/api/rag/embed-start', { method: 'POST' });
                            setTimeout(() => {
                              fetch('/api/rag/health').then((r) => r.json()).then(setRagHealth).catch(() => {});
                              setEmbedBusy(false);
                            }, 2000);
                          } catch { setEmbedBusy(false); }
                        }}
                        className="rounded border border-[#38bdf8]/40 px-2 py-0.5 text-[10px] text-[#7bd0ff] hover:bg-[#38bdf8]/15 disabled:opacity-50"
                      >
                        {embedBusy
                          ? (isEn ? 'Indexing bge-m3...' : 'İndeksleniyor...')
                          : (isEn ? 'Index bge-m3' : 'bge-m3 İndeksle')}
                      </button>
                    )}
                    {turns.length > 0 && (
                      <button
                        onClick={() => createNewChat(personaId)}
                        className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#94a3b8] hover:text-[#f8fafc]"
                      >
                        <MessageSquarePlus className="inline h-3 w-3 mr-0.5" />{isEn ? 'Reset Topic' : 'Yeni Konu'}
                      </button>
                    )}
                  </div>
                </div>

                {/* Expandable Field-Manual Prompt Library */}
                {showPrompts && (
                  <div className="rounded-lg border border-[#334155] bg-[#0b1120] p-3 space-y-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap gap-1">
                        {PROMPT_CATEGORIES.map((c) => (
                          <button
                            key={c.id}
                            onClick={() => { setPromptCat(c.id); setPromptSearch(''); }}
                            className={`rounded-md border px-2 py-1 text-[11px] font-semibold transition ${
                              !promptSearch && promptCat === c.id
                                ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'
                                : 'border-[#1e293b] bg-[#111827] text-[#cbd5e1] hover:border-[#38bdf8]'
                            }`}
                          >
                            {c.icon} {isEn ? c.labelEn : c.labelTr}
                          </button>
                        ))}
                      </div>
                      <input
                        value={promptSearch}
                        onChange={(e) => setPromptSearch(e.target.value)}
                        placeholder={isEn ? 'Search prompts (NVIS, snare, ORS...)' : 'Prompt ara (telsiz, tuzak, pemmican, ORS...)'}
                        className="w-48 rounded border border-[#334155] bg-[#070b16] px-2.5 py-1 text-[11px] text-[#f8fafc]"
                      />
                    </div>
                    <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2 max-h-44 overflow-y-auto pr-1">
                      {visiblePrompts.map((pr) => (
                        <div
                          key={pr.id}
                          className="flex items-center justify-between gap-1.5 rounded border border-[#1e293b] bg-[#111827] px-2.5 py-1.5 hover:border-[#38bdf8]"
                        >
                          <button
                            onClick={() => applyPromptItem(pr, true)}
                            className="flex-1 text-left min-w-0"
                            title={isEn ? pr.promptEn : pr.promptTr}
                          >
                            <div className="truncate text-[11px] font-semibold text-[#e2e8f0] hover:text-[#ffc174]">
                              {isEn ? pr.titleEn : pr.titleTr}
                            </div>
                          </button>
                          <button
                            onClick={() => applyPromptItem(pr, false)}
                            title={isEn ? 'Load into input box to edit' : 'Düzenlemek için yazma kutusuna doldur'}
                            className="shrink-0 rounded border border-[#334155] p-1 text-[#94a3b8] hover:border-[#f59e0b] hover:text-[#ffc174]"
                          >
                            <PenLine className="h-3 w-3" />
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {/* Conversation Thread */}
                <div
                  ref={scrollRef}
                  className="flex-1 min-h-[340px] max-h-[500px] overflow-y-auto space-y-4 rounded-lg border border-[#1e293b] bg-[#070b16] p-4"
                >
                  {turns.length === 0 ? (
                    <div className="h-full flex flex-col items-center justify-center text-center py-8 space-y-3">
                      <div className="rounded-2xl border border-[#f59e0b]/30 bg-[#f59e0b]/10 p-3 text-2xl">
                        {activePersona.icon}
                      </div>
                      <div className="max-w-lg space-y-1">
                        <div className="text-sm font-bold text-[#f8fafc]">
                          {isEn ? activePersona.nameEn : activePersona.nameTr}
                        </div>
                        <p className="text-xs text-[#94a3b8]">
                          {isEn
                            ? 'Full multi-turn memory is active: ask follow-up questions like "what if I have no filter?" or "explain step 2", switch expert personas anytime, and save all chats straight to USB.'
                            : 'Tam çok turlu bağlam hafızası aktif: "peki filtrem yoksa ne yapayım?" veya "2. adımı aç" gibi devam soruları sorabilir, yukarıdan uzman kişilik değiştirebilir ve sohbetlerinizi USB diske kaydedebilirsiniz.'}
                        </p>
                      </div>
                    </div>
                  ) : (
                    turns.map((turn) => {
                      const tPersona = AI_PERSONAS.find((p) => p.id === turn.personaId) || activePersona;
                      return (
                        <div key={turn.id} className="space-y-2.5">
                          <div className="flex justify-end">
                            <div className="max-w-[85%] rounded-xl rounded-tr-sm border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-3.5 py-2 text-xs font-medium text-[#fef3c7] whitespace-pre-wrap space-y-2">
                              {turn.images && turn.images.length > 0 && (
                                <div className="flex flex-wrap gap-1.5">
                                  {turn.images.map((im, idx) => (
                                    <img key={idx} src={im} alt="uploaded" className="max-h-36 rounded border border-[#f59e0b]/40 object-contain" />
                                  ))}
                                </div>
                              )}
                              <div>{turn.q}</div>
                            </div>
                          </div>
                          <div className="rounded-xl rounded-tl-sm border border-[#334155]/90 bg-[#0d1424] p-4 space-y-2">
                            <div className="flex items-center justify-between border-b border-[#1e293b] pb-1.5">
                              <span className="flex items-center gap-1.5 font-mono text-[10px] text-[#7bd0ff]">
                                <span>{tPersona.icon}</span>
                                <span className="font-bold text-[#ffc174]">{isEn ? tPersona.nameEn : tPersona.nameTr}</span>
                                <span className="text-[#64748b]">•</span>
                                <span>{snap.services.active_ai_model || 'RAG Engine'}</span>
                                {turn.streaming && <span className="text-[#56e5a9] animate-pulse ml-1">● {isEn ? 'typing' : 'yazıyor'}</span>}
                              </span>
                              {turn.answer && (
                                <div className="flex items-center gap-2">
                                  <OfflineTtsButton
                                    isEn={isEn}
                                    language={isEn ? 'en' : 'tr'}
                                    text={turn.answer}
                                  />
                                  <button
                                    onClick={() => copyText(turn.id, turn.answer)}
                                    className="text-[10px] font-mono text-[#94a3b8] hover:text-[#f8fafc] flex items-center gap-1"
                                  >
                                    {copiedId === turn.id ? <Check className="h-3 w-3 text-[#56e5a9]" /> : <Copy className="h-3 w-3" />}
                                    {copiedId === turn.id ? 'OK' : (isEn ? 'Copy' : 'Kopyala')}
                                  </button>
                                </div>
                              )}
                            </div>
                            <MarkdownView content={turn.answer} lang={lang} onOpenPdf={onOpenPdf} />
                            {turn.sources?.length > 0 && (
                              <div className="flex flex-wrap gap-1.5 pt-2 border-t border-[#1e293b]">
                                {turn.sources.map((s, si) => (
                                  <button
                                    key={si}
                                    onClick={() => onOpenPdf(s.file, s.page)}
                                    className="rounded border border-[#334155] bg-[#070b16] px-2 py-0.5 font-mono text-[10px] text-[#7bd0ff] hover:border-[#38bdf8]"
                                  >
                                    📄 {s.file.split('/').pop()} • s.{s.page}
                                  </button>
                                ))}
                              </div>
                            )}
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>

              {/* Input & Follow-Up Controls */}
              <div className="space-y-2 pt-3">
                {turns.length > 0 && (
                  <div className="flex flex-wrap gap-1.5 text-[11px]">
                    {(isEn
                      ? [
                          'Give an improvised alternative without special gear',
                          'Expand Step 2 with exact measurements & warnings',
                          'Summarize into a 30-second field checklist',
                        ]
                      : [
                          'Elimde özel ekipman yoksa alternatif çözüm ver',
                          '2. adımı net ölçüler ve tehlikelerle aç',
                          '30 saniyelik acil kontrol listesine özetle',
                        ]
                    ).map((fu) => (
                      <button
                        key={fu}
                        disabled={busy}
                        onClick={() => askQuestion(fu)}
                        className="rounded-full border border-[#334155] bg-[#0b1120] px-2.5 py-0.5 text-[#7bd0ff] hover:border-[#38bdf8] disabled:opacity-40"
                      >
                        ↳ {fu}
                      </button>
                    ))}
                  </div>
                )}
                {visionHint && (
                  <div className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-3 py-1.5 text-[11px] text-[#fcd34d]">
                    ⚠️ {visionHint}
                  </div>
                )}
                {pendingImages.length > 0 && (
                  <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[#334155] bg-[#0b1120] p-2">
                    {pendingImages.map((src, idx) => (
                      <div key={idx} className="relative group">
                        <img src={src} alt="preview" className="h-16 w-16 rounded border border-[#38bdf8]/40 object-cover" />
                        <button
                          type="button"
                          onClick={() => setPendingImages((prev) => prev.filter((_, i) => i !== idx))}
                          className="absolute -right-1.5 -top-1.5 rounded-full bg-[#93000a] p-0.5 text-[#ffdad6] hover:bg-[#ef4444]"
                          title={isEn ? 'Remove image' : 'Görseli kaldır'}
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </div>
                    ))}
                    <span className="text-[11px] text-[#7bd0ff] font-mono">
                      {pendingImages.length}/4 {isEn ? 'ready for --mmproj' : 'görsel analiz için hazır'}
                    </span>
                  </div>
                )}
                <div className="flex gap-2 items-end">
                  <input
                    ref={imageInputRef}
                    type="file"
                    accept="image/*"
                    multiple
                    className="hidden"
                    onChange={(e) => {
                      handleImageFiles(e.target.files);
                      e.target.value = '';
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => imageInputRef.current?.click()}
                    className="rounded-lg border border-[#334155] bg-[#0b1120] p-3 text-[#7bd0ff] hover:border-[#38bdf8]"
                    title={isEn ? 'Attach photo / camera shot for offline Vision (mmproj)' : 'Çevrimdışı Görsel AI (mmproj) için fotoğraf / ekran görüntüsü ekle'}
                  >
                    <Camera className="h-4 w-4" />
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      if (!imageInputRef.current) return;
                      imageInputRef.current.setAttribute('capture', 'environment');
                      imageInputRef.current.click();
                    }}
                    className="hidden sm:inline-flex rounded-lg border border-[#334155] bg-[#0b1120] p-3 text-[#6ee7b7] hover:border-[#10b981]"
                    title={isEn ? 'Attach gallery image (or Ctrl+V paste)' : 'Galeri görseli seç (veya Ctrl+V yapıştır)'}
                  >
                    <ImagePlus className="h-4 w-4" />
                  </button>
                  <OfflineVoiceMic
                    isEn={isEn}
                    hasWhisper={snap.services.has_whisper}
                    aiAlive={snap.services.ai}
                    promptHint={isEn ? 'Emergency shelter medical or technical prompt.' : 'Acil yardım, triyaj, sığınak veya teknik soru.'}
                    onTranscript={(txt) => setQuery((prev) => (prev.trim() ? `${prev.trim()} ${txt}` : txt))}
                  />
                  <textarea
                    ref={inputRef}
                    rows={2}
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    onPaste={(e) => {
                      const items = e.clipboardData?.items;
                      if (!items) return;
                      const imgFiles: File[] = [];
                      for (const it of Array.from(items)) {
                        if (it.type.startsWith('image/')) {
                          const f = it.getAsFile();
                          if (f) imgFiles.push(f);
                        }
                      }
                      if (imgFiles.length > 0) {
                        e.preventDefault();
                        handleImageFiles(imgFiles);
                      }
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.shiftKey) {
                        e.preventDefault();
                        askQuestion();
                      }
                    }}
                    placeholder={
                      isEn
                        ? `Ask ${activePersona.nameEn} or drop/paste an image (Ctrl+V)...`
                        : `${activePersona.nameTr} ile konuşun veya görsel/kamera ekleyin (Ctrl+V destekli)...`
                    }
                    className="flex-1 rounded-lg border border-[#334155] bg-[#070b16] px-3.5 py-2 text-sm text-[#f8fafc] focus:border-[#f59e0b] focus:outline-none resize-none"
                  />
                  {busy ? (
                    <button
                      onClick={stopGeneration}
                      className="rounded-lg border border-[#ef4444]/60 bg-[#93000a] px-4 py-3 text-xs font-bold text-[#ffdad6] hover:bg-[#b91c1c]"
                    >
                      <Square className="inline h-4 w-4 mr-1" />{isEn ? 'Stop' : 'Durdur'}
                    </button>
                  ) : (
                    <button
                      onClick={() => askQuestion()}
                      disabled={!query.trim() && pendingImages.length === 0}
                      className="rounded-lg bg-[#f59e0b] px-4 py-3 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
                    >
                      <Send className="inline h-4 w-4 mr-1" />{isEn ? 'Send' : 'Gönder'}
                    </button>
                  )}
                </div>
              </div>
            </div>

            {/* Sources Side Column */}
            <div className="tactical-panel rounded-xl p-4 lg:col-span-4 max-h-[790px] overflow-y-auto space-y-3">
              <div className="flex items-center justify-between border-b border-[#1e293b] pb-2">
                <span className="font-semibold text-sm text-[#f8fafc]">
                  {isEn ? 'Matched PDF Excerpts' : 'Eşleşen Kaynak PDF Bölümleri'}
                </span>
                <span className="font-mono text-xs text-[#38bdf8]">{activeSources.length} {isEn ? 'sources' : 'kaynak'}</span>
              </div>
              {activeSources.length === 0 && (
                <p className="text-xs text-[#94a3b8]">
                  {isEn
                    ? 'Matching AFAD, Red Crescent, Hesperian and Survival PDF pages will appear here.'
                    : 'Soru sorduğunuzda eşleşen AFAD/Kızılay/Hesperian/FM sayfaları burada görünür ve tek tıkla açılır.'}
                </p>
              )}
              {activeSources.map((s, i) => (
                <div key={i} className="rounded-lg border border-[#1e293b] bg-[#070b16] p-3 space-y-2 text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <button
                      onClick={() => onOpenPdf(s.file, s.page)}
                      className="truncate text-left font-bold text-[#38bdf8] hover:underline"
                    >
                      <FileText className="inline h-3.5 w-3.5 mr-1" />
                      {s.file.split('/').pop()} (s.{s.page})
                    </button>
                    <span className="shrink-0 rounded border border-[#10b981]/40 bg-[#10b981]/10 px-1.5 py-0.5 font-mono text-[10px] text-[#56e5a9]">
                      {(s.modes || []).join('+')}
                    </span>
                  </div>
                  <p className="text-[#cbd5e1] leading-relaxed break-words">{s.content.slice(0, 420)}</p>
                  {(s.doc_type || s.doc_tags || typeof s.ocr_confidence === 'number') && (
                    <div className="flex flex-wrap items-center gap-1.5 font-mono text-[10px] text-[#94a3b8]">
                      {s.doc_type && (
                        <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[#cbd5e1]">
                          {s.doc_type}
                        </span>
                      )}
                      {typeof s.ocr_confidence === 'number' && s.ocr_confidence < 0.995 && (
                        <span className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-1.5 py-0.5 text-[#ffc174]">
                          OCR %{Math.round(s.ocr_confidence * 100)}
                        </span>
                      )}
                      {s.doc_tags &&
                        s.doc_tags
                          .split(',')
                          .map((tg) => tg.trim())
                          .filter(Boolean)
                          .map((tg) => (
                            <span key={tg} className="rounded border border-[#38bdf8]/30 bg-[#38bdf8]/10 px-1.5 py-0.5 text-[#7bd0ff]">
                              #{tg}
                            </span>
                          ))}
                    </div>
                  )}
                  {trPreview[i] && (
                    <div className="rounded border border-[#38bdf8]/30 bg-[#111827] p-2 text-[#7bd0ff]">{trPreview[i]}</div>
                  )}
                  <div className="flex gap-2">
                    <button
                      onClick={() => translateSource(i, s.content.slice(0, 600))}
                      className="rounded border border-[#334155] px-2 py-1 text-[11px] text-[#cbd5e1] hover:border-[#f59e0b]"
                    >
                      <Languages className="inline h-3 w-3 mr-1" />{isEn ? 'Translate' : 'Türkçeye Çevir'}
                    </button>
                    {s.file.toLowerCase().endsWith('.pdf') && (
                      <button
                        onClick={() => onOpenPdf(s.file, s.page)}
                        className="rounded border border-[#334155] px-2 py-1 text-[11px] text-[#7bd0ff] hover:border-[#38bdf8]"
                      >
                        {isEn ? 'Open Page →' : 'Sayfada Aç →'}
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          <div className="space-y-3 lg:col-span-8">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4 font-mono text-xs">
              <div className="tactical-panel rounded-xl p-3">
                <div className="text-[#94a3b8]">{isEn ? 'SYSTEM RAM' : 'SİSTEM RAM'}</div>
                <div className="mt-1 text-base font-bold text-[#f8fafc]">{snap.free_ram_gb} GB / {snap.total_ram_gb} GB</div>
              </div>
              <div className="tactical-panel rounded-xl p-3">
                <div className="text-[#94a3b8]">{isEn ? 'CPU THREADS' : 'CPU İŞ PARÇACIĞI'}</div>
                <div className="mt-1 text-base font-bold text-[#38bdf8]">{snap.cpu_threads} {isEn ? 'Cores' : 'Çekirdek'}</div>
              </div>
              <div className="tactical-panel rounded-xl p-3">
                <div className="text-[#94a3b8]">{isEn ? 'DETECTED GPU / VRAM' : 'ALGILANAN GPU / VRAM'}</div>
                <div className="mt-1 text-sm font-bold text-[#ffc174] truncate" title={snap.hardware?.gpu_name || 'CPU'}>
                  {snap.hardware?.gpu_name || 'CPU Only'} {snap.hardware?.vram_mb ? `(${snap.hardware.vram_mb} MB)` : ''}
                </div>
              </div>
              <div className="tactical-panel rounded-xl p-3">
                <div className="text-[#94a3b8]">{isEn ? 'RAG EMBEDDING' : 'GÖMME MOTORU'}</div>
                <div className="mt-1 text-sm font-bold text-[#10b981]">
                  bge-m3 ({ragHealth?.vectors ?? 0}/{ragHealth?.chunks ?? 0})
                </div>
              </div>
            </div>

            {hwMsg && <div className="rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-3 py-2 text-xs text-[#7bd0ff]">{hwMsg}</div>}

            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              {snap.models.map((m) => {
                const isAct = snap.services.active_ai_model === m.filename;
                const is14B = m.filename.includes('14B');
                const domTag = !m.is_embedding ? getModelDomainTag(m.filename) : null;
                return (
                  <div
                    key={m.filename}
                    className={`tactical-panel rounded-xl p-4 space-y-2 ${isAct ? 'border-[#10b981]' : ''}`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="font-bold text-sm text-[#f8fafc] break-all">{m.filename}</span>
                      <div className="flex items-center gap-1 shrink-0">
                        {domTag && (
                          <span className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-1.5 py-0.5 font-mono text-[10px] text-[#ffc174]">
                            {domTag.icon} {domTag.label}
                          </span>
                        )}
                        <span className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 font-mono text-xs text-[#7bd0ff]">
                          {m.size_gb} GB
                        </span>
                      </div>
                    </div>
                    {is14B && snap.total_ram_gb <= 16.5 && (
                      <div className="text-[11px] text-[#ffc174]">
                        {isEn ? 'Context=4096 recommended on 16 GB RAM machines.' : '16 GB RAM makinelerde Bağlam=4096 önerilir.'}
                      </div>
                    )}
                    {!m.is_embedding ? (
                      <div className="flex justify-between items-center pt-1">
                        <span className="font-mono text-[11px] text-[#94a3b8]">
                          GPU: {m.recommended_layers} {isEn ? 'layers' : 'katman'}
                        </span>
                        <button
                          onClick={() => {
                            const n = { ...cfg, model: m.filename, gpu_layers: m.recommended_layers, context_size: m.recommended_ctx };
                            setCfg(n);
                            applyAiConfig(n);
                          }}
                          className={`rounded-md px-3 py-1 text-xs font-bold ${isAct ? 'bg-[#10b981] text-[#0b1120]' : 'bg-[#f59e0b] text-[#0b1120]'}`}
                        >
                          {isAct ? (isEn ? 'Active (Reload)' : 'Aktif (Yeniden Yükle)') : (isEn ? 'Start Hot-Swap' : 'Hot-Swap Başlat')}
                        </button>
                      </div>
                    ) : (
                      <div className="font-mono text-[11px] text-[#56e5a9]">
                        {isEn ? 'Auto-attached for RAG Vector Engine' : 'RAG Vektör Motoru için otomatik bağlanır'}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          <div className="tactical-panel rounded-xl p-4 space-y-4 lg:col-span-4">
            <div className="flex items-center justify-between">
              <span className="font-bold text-sm text-[#f8fafc]">{isEn ? 'Live KoboldCpp Parameters' : 'Canlı KoboldCpp Parametreleri'}</span>
              <Sparkles className="h-4 w-4 text-[#f59e0b]" />
            </div>
            <div>
              <label className="flex justify-between text-xs text-[#cbd5e1]">
                <span>{isEn ? 'GPU Layers (--gpulayers)' : 'GPU Katmanı (--gpulayers)'}</span>
                <span className="font-mono text-[#f59e0b]">{cfg.gpu_layers}</span>
              </label>
              <input type="range" min={0} max={99} value={cfg.gpu_layers} onChange={(e) => setCfg({ ...cfg, gpu_layers: Number(e.target.value) })} className="w-full accent-[#f59e0b]" />
            </div>
            <div>
              <label className="block text-xs text-[#cbd5e1] mb-1">{isEn ? 'Context Window' : 'Bağlam Penceresi (Context)'}</label>
              <div className="grid grid-cols-2 gap-2 text-xs font-mono">
                {[4096, 8192].map((c) => (
                  <button
                    key={c}
                    onClick={() => setCfg({ ...cfg, context_size: c })}
                    className={`rounded border py-1.5 ${cfg.context_size === c ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120] font-bold' : 'border-[#334155] bg-[#0b1120]'}`}
                  >
                    {c}
                  </button>
                ))}
              </div>
            </div>
            <div>
              <label className="block text-xs text-[#cbd5e1] mb-1">{isEn ? 'Acceleration Backend' : 'Hızlanma Backend'}</label>
              <div className={`grid gap-2 text-xs ${snap.hardware?.has_cuda ? 'grid-cols-3' : 'grid-cols-2'}`}>
                {[
                  ...(snap.hardware?.has_cuda ? [['cuda', 'NVIDIA CUDA']] : []),
                  ['vulkan', 'Vulkan GPU'],
                  ['cpu', isEn ? 'CPU Only' : 'Sadece CPU'],
                ].map(([id, lbl]) => (
                  <button
                    key={id}
                    onClick={() => setCfg({ ...cfg, mode: id })}
                    className={`rounded border py-1.5 ${cfg.mode === id ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff] font-bold' : 'border-[#334155] bg-[#0b1120]'}`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
            <label className="flex items-center gap-2 text-xs text-[#cbd5e1]">
              <input type="checkbox" checked={cfg.use_bge_m3} onChange={(e) => setCfg({ ...cfg, use_bge_m3: e.target.checked })} className="accent-[#10b981]" />
              {isEn ? 'Load bge-m3 RAG Embeddings' : 'bge-m3 RAG Embeddings Yükle'}
            </label>

            <div className="rounded-lg border border-[#1e293b] bg-[#080d1a] p-3 space-y-2.5 text-xs">
              <div className="flex items-center justify-between">
                <span className="font-semibold text-[#e2e8f0]">
                  🌐 {isEn ? 'Distributed LAN GPU (--rpcmode)' : 'LAN Dağıtık GPU/RAM (--rpcmode)'}
                </span>
                <span className="font-mono text-[10px] text-[#7bd0ff]">
                  {(cfg.rpc_mode || 'disabled').toUpperCase()}
                </span>
              </div>
              <div className="grid grid-cols-3 gap-1.5 text-[11px]">
                {([
                  ['disabled', isEn ? 'Local Only' : 'Yerel'],
                  ['connect', isEn ? 'Connect' : 'Bağlan'],
                  ['host', isEn ? 'Share Host' : 'Paylaş'],
                ] as const).map(([rm, lbl]) => (
                  <button
                    key={rm}
                    type="button"
                    onClick={() => {
                      setRpcProbeMsg(null);
                      setCfg({ ...cfg, rpc_mode: rm, rpc_port: cfg.rpc_port || 5551 });
                    }}
                    className={`rounded border py-1 ${
                      (cfg.rpc_mode || 'disabled') === rm
                        ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff] font-bold'
                        : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
              {cfg.rpc_mode === 'host' && (
                <div className="space-y-1.5 text-[11px] text-[#94a3b8]">
                  <div className="flex items-center gap-2">
                    <span className="shrink-0">{isEn ? 'Port:' : 'Port:'}</span>
                    <input
                      type="number"
                      min={1024}
                      max={65535}
                      value={cfg.rpc_port || 5551}
                      onChange={(e) => setCfg({ ...cfg, rpc_port: Number(e.target.value) || 5551 })}
                      className="w-24 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]"
                    />
                    <span className="font-mono text-[#6ee7b7] truncate">{snap.lan_ip || '127.0.0.1'}:{cfg.rpc_port || 5551}</span>
                  </div>
                  <p>{isEn ? 'Shares local GPU/RAM over LAN (disables local LLM server on this node).' : 'Bu PC’nin GPU/RAM gücünü ağdaki ana PC ile paylaşır.'}</p>
                </div>
              )}
              {cfg.rpc_mode === 'connect' && (
                <div className="space-y-1.5 text-[11px]">
                  <div className="flex gap-1.5">
                    <input
                      value={cfg.rpc_targets || ''}
                      onChange={(e) => setCfg({ ...cfg, rpc_targets: e.target.value })}
                      placeholder="192.168.1.42:5551, 192.168.1.43:5551"
                      className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]"
                    />
                    <button
                      type="button"
                      disabled={rpcProbing || !(cfg.rpc_targets || '').trim()}
                      onClick={async () => {
                        setRpcProbing(true);
                        setRpcProbeMsg(null);
                        try {
                          const r = await fetch('/api/ai/rpc-probe', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify({ target: cfg.rpc_targets || '' }),
                          });
                          const j = await r.json();
                          if (r.ok && j.reachable) {
                            const lat = j.results?.[0]?.latency_ms;
                            setRpcProbeMsg(isEn ? `✓ Reachable (${lat ?? '?'} ms)` : `✓ Erişilebilir (${lat ?? '?'} ms)`);
                          } else {
                            setRpcProbeMsg(j?.error || j?.results?.[0]?.error || (isEn ? 'Unreachable' : 'Erişilemedi'));
                          }
                        } catch {
                          setRpcProbeMsg(isEn ? 'Probe error' : 'Test hatası');
                        } finally {
                          setRpcProbing(false);
                        }
                      }}
                      className="rounded border border-[#38bdf8]/40 bg-[#0b1120] px-2.5 py-1 font-semibold text-[#7bd0ff] disabled:opacity-50"
                    >
                      {rpcProbing ? '...' : (isEn ? 'Probe' : 'Test')}
                    </button>
                  </div>
                  {rpcProbeMsg && (
                    <div className={`font-mono text-[10px] ${rpcProbeMsg.startsWith('✓') ? 'text-[#6ee7b7]' : 'text-[#ffb4ab]'}`}>
                      {rpcProbeMsg}
                    </div>
                  )}
                </div>
              )}
            </div>
            <div className="flex gap-2">
              <button onClick={() => applyAiConfig()} className="flex-1 rounded-lg bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120]">
                {isEn ? 'Apply & Start' : 'Uygula & Başlat'}
              </button>
              <button
                onClick={async () => { await fetch('/api/ai/stop', { method: 'POST' }); onRefresh(); setHwMsg(isEn ? 'AI stopped.' : 'AI durduruldu.'); }}
                className="rounded-lg border border-[#ffb4ab]/40 bg-[#93000a]/40 px-3 py-2 text-xs text-[#ffdad6]"
              >
                <Square className="inline h-3.5 w-3.5" /> {isEn ? 'Stop' : 'Durdur'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
