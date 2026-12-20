import { useEffect, useState } from 'react';
import { Loader2, Square, Volume2 } from 'lucide-react';

type StopCb = () => void;

let activeAudio: HTMLAudioElement | null = null;
let activeUrl: string | null = null;
let activeAbort: AbortController | null = null;
let activeStopNotify: StopCb | null = null;

export function stopAllOfflineTts() {
  try { activeAbort?.abort(); } catch {}
  activeAbort = null;
  if (activeAudio) {
    try {
      activeAudio.pause();
      activeAudio.currentTime = 0;
    } catch {}
    activeAudio = null;
  }
  if (activeUrl) {
    try { URL.revokeObjectURL(activeUrl); } catch {}
    activeUrl = null;
  }
  try { window.speechSynthesis?.cancel(); } catch {}
  if (activeStopNotify) {
    const fn = activeStopNotify;
    activeStopNotify = null;
    fn();
  }
}

export async function speakOfflineTts(
  text: string,
  language: string,
  callbacks?: { onStart?: () => void; onEnd?: () => void; onError?: (msg: string) => void },
) {
  const clean = text.trim();
  if (!clean) return;
  stopAllOfflineTts();

  const ac = new AbortController();
  activeAbort = ac;
  const finish = () => {
    if (activeAbort === ac) activeAbort = null;
    if (activeStopNotify === finish) activeStopNotify = null;
    callbacks?.onEnd?.();
  };
  activeStopNotify = finish;

  try {
    const r = await fetch('/api/audio/tts', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text: clean, language: language || 'auto' }),
      signal: ac.signal,
    });
    if (ac.signal.aborted) return;

    if (r.ok) {
      const blob = await r.blob();
      if (ac.signal.aborted) return;
      const url = URL.createObjectURL(blob);
      const audio = new Audio(url);
      activeAudio = audio;
      activeUrl = url;
      audio.onended = () => {
        if (activeUrl === url) {
          URL.revokeObjectURL(url);
          activeUrl = null;
        }
        if (activeAudio === audio) activeAudio = null;
        finish();
      };
      audio.onerror = () => {
        if (activeUrl === url) {
          URL.revokeObjectURL(url);
          activeUrl = null;
        }
        if (activeAudio === audio) activeAudio = null;
        callbacks?.onError?.(language === 'en' ? 'Audio playback error' : 'Ses çalma hatası');
        finish();
      };
      callbacks?.onStart?.();
      await audio.play();
      return;
    }

    // Fallback gracefully to local OS Web Speech API if Piper/Kobold TTS not downloaded yet
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      const u = new SpeechSynthesisUtterance(clean);
      u.lang = language === 'en' ? 'en-US' : language === 'tr' ? 'tr-TR' : language || 'tr-TR';
      u.onend = () => finish();
      u.onerror = () => finish();
      callbacks?.onStart?.();
      window.speechSynthesis.speak(u);
      return;
    }

    const errJson = await r.json().catch(() => null);
    callbacks?.onError?.(errJson?.error || (language === 'en' ? 'TTS not ready' : 'TTS hazır değil'));
    finish();
  } catch (e: unknown) {
    if ((e as { name?: string })?.name === 'AbortError') return;
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      try {
        const u = new SpeechSynthesisUtterance(clean);
        u.lang = language === 'en' ? 'en-US' : 'tr-TR';
        u.onend = () => finish();
        u.onerror = () => finish();
        callbacks?.onStart?.();
        window.speechSynthesis.speak(u);
        return;
      } catch {}
    }
    callbacks?.onError?.(language === 'en' ? 'Audio engine unreachable' : 'Ses motoru erişilemedi');
    finish();
  }
}

interface OfflineTtsButtonProps {
  text: string;
  language?: string;
  isEn: boolean;
  compact?: boolean;
  labelTr?: string;
  labelEn?: string;
  className?: string;
}

export function OfflineTtsButton({
  text,
  language,
  isEn,
  compact = true,
  labelTr,
  labelEn,
  className = '',
}: OfflineTtsButtonProps) {
  const [loading, setLoading] = useState(false);
  const [playing, setPlaying] = useState(false);

  useEffect(() => () => {
    if (playing) stopAllOfflineTts();
  }, [playing]);

  const handleClick = async () => {
    if (playing || loading) {
      stopAllOfflineTts();
      setLoading(false);
      setPlaying(false);
      return;
    }
    setLoading(true);
    await speakOfflineTts(text, language || (isEn ? 'en' : 'tr'), {
      onStart: () => {
        setLoading(false);
        setPlaying(true);
      },
      onEnd: () => {
        setLoading(false);
        setPlaying(false);
      },
      onError: () => {
        setLoading(false);
        setPlaying(false);
      },
    });
  };

  const label = playing
    ? (isEn ? 'Stop' : 'Durdur')
    : loading
      ? (isEn ? 'Loading...' : 'Ses...')
      : (isEn ? (labelEn || 'Read Aloud') : (labelTr || 'Sesli Oku'));

  return (
    <button
      type="button"
      onClick={() => void handleClick()}
      title={isEn ? 'Offline Piper / TTS speech playback' : 'Çevrimdışı sesli okuma (Piper TTS)'}
      className={`inline-flex items-center gap-1 rounded border transition ${
        compact ? 'px-2 py-0.5 text-[10px]' : 'px-2.5 py-1 text-xs'
      } ${
        playing
          ? 'border-[#ef4444]/60 bg-[#93000a] text-[#ffdad6]'
          : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8] hover:text-[#7bd0ff]'
      } ${className}`}
    >
      {loading ? (
        <Loader2 className="h-3 w-3 animate-spin" />
      ) : playing ? (
        <Square className="h-3 w-3 fill-current" />
      ) : (
        <Volume2 className="h-3 w-3 text-[#7bd0ff]" />
      )}
      <span>{label}</span>
    </button>
  );
}

