import { useEffect, useRef, useState } from 'react';
import { Loader2, Mic, Square } from 'lucide-react';

interface OfflineVoiceMicProps {
  isEn: boolean;
  hasWhisper?: boolean;
  aiAlive?: boolean;
  language?: string;
  promptHint?: string;
  compact?: boolean;
  className?: string;
  onTranscript: (text: string) => void;
}

export function downsampleAndEncodeWav(chunks: Float32Array[], inRate: number, outRate = 16000): string {
  const totalLen = chunks.reduce((acc, c) => acc + c.length, 0);
  const merged = new Float32Array(totalLen);
  let off = 0;
  for (const c of chunks) {
    merged.set(c, off);
    off += c.length;
  }

  const ratio = inRate > 0 ? inRate / outRate : 1;
  const outLen = Math.max(1, Math.floor(merged.length / ratio));
  const buf = new ArrayBuffer(44 + outLen * 2);
  const view = new DataView(buf);

  const writeStr = (pos: number, s: string) => {
    for (let i = 0; i < s.length; i += 1) view.setUint8(pos + i, s.charCodeAt(i));
  };

  writeStr(0, 'RIFF');
  view.setUint32(4, 36 + outLen * 2, true);
  writeStr(8, 'WAVE');
  writeStr(12, 'fmt ');
  view.setUint32(16, 16, true); // PCM
  view.setUint16(20, 1, true); // linear PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, outRate, true);
  view.setUint32(28, outRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeStr(36, 'data');
  view.setUint32(40, outLen * 2, true);

  let wPos = 44;
  for (let i = 0; i < outLen; i += 1) {
    const start = Math.floor(i * ratio);
    const end = Math.min(merged.length, Math.max(start + 1, Math.floor((i + 1) * ratio)));
    let sum = 0;
    for (let j = start; j < end; j += 1) sum += merged[j];
    const avg = sum / Math.max(1, end - start);
    const clamped = Math.max(-1, Math.min(1, avg));
    view.setInt16(wPos, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
    wPos += 2;
  }

  const bytes = new Uint8Array(buf);
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return `data:audio/wav;base64,${btoa(bin)}`;
}

export function OfflineVoiceMic({
  isEn,
  hasWhisper,
  aiAlive,
  language,
  promptHint,
  compact = false,
  className = '',
  onTranscript,
}: OfflineVoiceMicProps) {
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [secs, setSecs] = useState(0);
  const [errMsg, setErrMsg] = useState<string | null>(null);

  const streamRef = useRef<MediaStream | null>(null);
  const ctxRef = useRef<AudioContext | null>(null);
  const procRef = useRef<ScriptProcessorNode | null>(null);
  const chunksRef = useRef<Float32Array[]>([]);
  const rateRef = useRef<number>(48000);
  const timerRef = useRef<number | null>(null);

  const releaseAudio = () => {
    if (timerRef.current !== null) {
      window.clearInterval(timerRef.current);
      timerRef.current = null;
    }
    try { procRef.current?.disconnect(); } catch {}
    procRef.current = null;
    try { streamRef.current?.getTracks().forEach((t) => t.stop()); } catch {}
    streamRef.current = null;
    try { void ctxRef.current?.close(); } catch {}
    ctxRef.current = null;
  };

  useEffect(() => () => releaseAudio(), []);

  const stopAndTranscribe = async () => {
    const chunks = chunksRef.current.slice();
    const rate = rateRef.current;
    chunksRef.current = [];
    setRecording(false);
    releaseAudio();

    if (chunks.length === 0) {
      return;
    }
    setBusy(true);
    setErrMsg(null);
    try {
      const audioData = downsampleAndEncodeWav(chunks, rate, 16000);
      const r = await fetch('/api/audio/transcribe', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          audio_data: audioData,
          language: language || (isEn ? 'en' : 'tr'),
          prompt: promptHint || '',
        }),
      });
      const j = await r.json();
      if (!r.ok || !j?.ok) {
        setErrMsg(
          j?.error ||
            (isEn ? 'Offline Whisper transcription failed.' : 'Çevrimdışı Whisper dikte hatası.'),
        );
        return;
      }
      const txt = String(j.text || '').trim();
      if (txt) {
        onTranscript(txt);
      } else {
        setErrMsg(isEn ? 'No speech detected in clip.' : 'Kayıtta konuşma algılanamadı.');
      }
    } catch {
      setErrMsg(isEn ? 'Audio transcription endpoint unreachable.' : 'Ses dikte servisine ulaşılamadı.');
    } finally {
      setBusy(false);
    }
  };

  const startRecording = async () => {
    setErrMsg(null);
    if (hasWhisper === false) {
      setErrMsg(
        isEn
          ? 'Whisper model (ggml-small-q5_1.bin) missing — install in Setup.'
          : 'Whisper modeli eksik (Kurulumdan ggml-small-q5_1.bin yükleyin).',
      );
      return;
    }
    if (!navigator.mediaDevices?.getUserMedia) {
      setErrMsg(
        isEn
          ? 'Microphone API blocked (requires localhost or HTTPS certificate).'
          : 'Mikrofon erişimi engelli (localhost veya HTTPS sertifikası gerekir).',
      );
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true, channelCount: 1 },
      });
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const ctx = new AudioCtx();
      rateRef.current = ctx.sampleRate || 48000;
      const src = ctx.createMediaStreamSource(stream);
      const proc = ctx.createScriptProcessor(4096, 1, 1);
      chunksRef.current = [];
      proc.onaudioprocess = (ev) => {
        const ch = ev.inputBuffer.getChannelData(0);
        chunksRef.current.push(new Float32Array(ch));
      };
      src.connect(proc);
      const mute = ctx.createGain();
      mute.gain.value = 0;
      proc.connect(mute);
      mute.connect(ctx.destination);

      streamRef.current = stream;
      ctxRef.current = ctx;
      procRef.current = proc;
      setSecs(0);
      setRecording(true);
      timerRef.current = window.setInterval(() => {
        setSecs((s) => {
          if (s + 1 >= 45) {
            void stopAndTranscribe();
            return 45;
          }
          return s + 1;
        });
      }, 1000);
    } catch {
      releaseAudio();
      setErrMsg(isEn ? 'Microphone permission denied or no input device.' : 'Mikrofon izni verilmedi veya mikrofon bulunamadı.');
    }
  };

  const toggle = () => {
    if (busy) return;
    if (recording) void stopAndTranscribe();
    else void startRecording();
  };

  const title = recording
    ? (isEn ? 'Stop & transcribe offline speech' : 'Kaydı durdur ve çevrimdışı metne dönüştür')
    : (isEn ? 'Offline Voice Dictation (Whisper STT)' : 'Çevrimdışı Sesli Dikte (Whisper STT)');

  return (
    <div className={`${compact ? 'inline-flex items-center gap-1.5' : 'inline-flex flex-col items-center gap-2'} ${className}`}>
      <button
        type="button"
        onClick={toggle}
        disabled={busy}
        title={title}
        className={`inline-flex items-center justify-center gap-2 border transition ${
          compact ? 'rounded-lg px-2.5 py-1 text-xs' : 'rounded-xl px-6 py-3.5 text-sm font-bold shadow-lg'
        } ${
          recording
            ? 'border-[#ef4444] bg-[#93000a] text-[#ffdad6] animate-pulse font-bold'
            : busy
              ? 'border-[#f59e0b]/50 bg-[#0b1120] text-[#ffc174]'
              : hasWhisper === false
                ? 'border-[#334155] bg-[#0b1120] text-[#94a3b8] hover:border-[#475569]'
                : 'border-[#f59e0b]/60 bg-[#111827] text-[#f59e0b] hover:border-[#f59e0b] hover:bg-[#1e293b]'
        }`}
      >
        {busy ? (
          <Loader2 className={compact ? 'h-4 w-4 animate-spin' : 'h-5 w-5 animate-spin'} />
        ) : recording ? (
          <Square className={compact ? 'h-3.5 w-3.5 fill-current' : 'h-4 w-4 fill-current'} />
        ) : (
          <Mic className={compact ? 'h-4 w-4' : 'h-5 w-5'} />
        )}
        {!compact && (
          <span>
            {busy
              ? (isEn ? 'Transcribing audio...' : 'Ses çözülüyor...')
              : recording
                ? (isEn ? `Recording 0:${String(secs).padStart(2, '0')} — Tap to Stop` : `Kaydediliyor 0:${String(secs).padStart(2, '0')} — Gönder`)
                : (isEn ? 'Tap to Speak (Whisper)' : 'Konuşmak İçin Bas (Whisper)')}
          </span>
        )}
        {compact && (recording || busy) && (
          <span>
            {busy
              ? (isEn ? 'Transcribing...' : 'Çözülüyor...')
              : `0:${String(secs).padStart(2, '0')}`}
          </span>
        )}
        {!recording && !busy && compact && (
          <span>{isEn ? 'Dictate' : 'Sesle Yaz'}</span>
        )}
      </button>
      {errMsg && (
        <span
          className={compact
            ? 'max-w-[220px] truncate text-[11px] text-[#ffb4ab]'
            : 'max-w-xs text-center text-xs leading-snug text-[#ffb4ab] whitespace-normal'}
          title={errMsg}
        >
          {errMsg}
        </span>
      )}
    </div>
  );
}
