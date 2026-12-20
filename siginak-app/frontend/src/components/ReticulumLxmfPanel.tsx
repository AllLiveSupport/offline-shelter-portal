import { useCallback, useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  Copy,
  KeyRound,
  Lock,
  Mic,
  Play,
  RefreshCw,
  Send,
  Square,
  UserPlus,
  Volume2,
} from 'lucide-react';
import { downsampleAndEncodeWav } from './OfflineVoiceMic';

interface RnsIdentity {
  display_name: string;
  dest_hash: string;
  x25519_pub_b64: string;
  ed25519_pub_b64: string;
}

interface RnsPeer {
  dest_hash: string;
  display_name: string;
  x25519_pub_b64: string;
  ed25519_pub_b64: string;
  endpoint_url: string;
  last_seen: number;
}

interface RnsOutboxItem {
  envelope: { msg_id: string; dest_hash: string };
  preview: string;
  target_url: string;
  status: string;
  attempts: number;
  created_at: number;
  has_voice: boolean;
}

interface RnsInboxItem {
  msg_id: string;
  source_hash: string;
  source_name: string;
  title: string;
  content: string;
  voice_c2_b64: string;
  voice_c2_bytes: number;
  signature_valid: boolean;
  received_at: number;
}

interface RnsStatus {
  ok: boolean;
  identity: RnsIdentity;
  peers: RnsPeer[];
  outbox: RnsOutboxItem[];
  inbox: RnsInboxItem[];
  stats: { queued: number; delivered: number; inbox_count: number; peer_count: number };
}

export function ReticulumLxmfPanel({ isEn }: { isEn: boolean }) {
  const [rns, setRns] = useState<RnsStatus | null>(null);
  const [peerJson, setPeerJson] = useState('');
  const [showPeerForm, setShowPeerForm] = useState(false);
  const [destHash, setDestHash] = useState('');
  const [msgTitle, setMsgTitle] = useState('LXMF');
  const [msgText, setMsgText] = useState('');
  const [peerPin, setPeerPin] = useState('');
  const [deliverNow, setDeliverNow] = useState(true);
  const [statusNote, setStatusNote] = useState('');
  const [errNote, setErrNote] = useState('');
  const [copiedId, setCopiedId] = useState(false);

  // 2400 bps Codec2-class voice clip state
  const [recording, setRecording] = useState(false);
  const [voiceC2, setVoiceC2] = useState<{ c2_b64: string; wav_bytes: number; c2_bytes: number; duration_ms: number } | null>(null);
  const [playingId, setPlayingId] = useState<string | null>(null);
  const audioStreamRef = useRef<MediaStream | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const procRef = useRef<ScriptProcessorNode | null>(null);
  const chunksRef = useRef<Float32Array[]>([]);

  const fetchRns = useCallback(async () => {
    try {
      const r = await fetch('/api/rns/status');
      if (r.ok) {
        const j: RnsStatus = await r.json();
        setRns(j);
        if (!destHash && j.peers.length > 0) {
          setDestHash(j.peers[0].dest_hash);
        }
      }
    } catch {}
  }, [destHash]);

  useEffect(() => {
    fetchRns();
  }, [fetchRns]);

  const stopRecording = async () => {
    setRecording(false);
    try { procRef.current?.disconnect(); } catch {}
    procRef.current = null;
    try { audioStreamRef.current?.getTracks().forEach((t) => t.stop()); } catch {}
    audioStreamRef.current = null;
    const rate = audioCtxRef.current?.sampleRate || 48000;
    try { await audioCtxRef.current?.close(); } catch {}
    audioCtxRef.current = null;

    if (chunksRef.current.length === 0) return;
    const wavDataUri = downsampleAndEncodeWav(chunksRef.current, rate, 8000);
    chunksRef.current = [];
    const resp = await fetch('/api/rns/voice/encode', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ wav_b64: wavDataUri }),
    });
    const j = await resp.json().catch(() => ({}));
    if (resp.ok && j.ok) {
      setVoiceC2({ c2_b64: j.c2_b64, wav_bytes: j.wav_bytes, c2_bytes: j.c2_bytes, duration_ms: j.duration_ms });
    } else {
      setErrNote(j.error || (isEn ? 'Codec2 audio compression failed' : 'Codec2 ses sıkıştırma hatası'));
    }
  };

  const startRecording = async () => {
    setErrNote('');
    setVoiceC2(null);
    if (!navigator.mediaDevices?.getUserMedia) {
      setErrNote(isEn ? 'Microphone requires HTTPS or desktop WebView' : 'Mikrofon erişimi masaüstü veya HTTPS gerektirir');
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true } });
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const ctx = new Ctx();
      const src = ctx.createMediaStreamSource(stream);
      const proc = ctx.createScriptProcessor(4096, 1, 1);
      chunksRef.current = [];
      proc.onaudioprocess = (ev) => {
        const ch = ev.inputBuffer.getChannelData(0);
        chunksRef.current.push(new Float32Array(ch));
      };
      src.connect(proc);
      proc.connect(ctx.destination);
      audioStreamRef.current = stream;
      audioCtxRef.current = ctx;
      procRef.current = proc;
      setRecording(true);
    } catch (e: unknown) {
      setErrNote(String(e));
    }
  };

  const copyIdentityCard = () => {
    if (!rns?.identity) return;
    const card = JSON.stringify({
      ...rns.identity,
      endpoint_url: `${location.protocol}//${location.host}`,
    });
    navigator.clipboard?.writeText(card).catch(() => {});
    setCopiedId(true);
    setTimeout(() => setCopiedId(false), 1800);
  };

  const importPeerJson = async () => {
    setErrNote('');
    try {
      const parsed = JSON.parse(peerJson.trim());
      const r = await fetch('/api/rns/peer', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(parsed),
      });
      const j = await r.json();
      if (!r.ok || !j.ok) {
        setErrNote(j.error || (isEn ? 'Could not import peer card' : 'Eş kartı eklenemedi'));
        return;
      }
      setPeerJson('');
      setShowPeerForm(false);
      setDestHash(j.peer.dest_hash);
      setStatusNote(
        isEn
          ? `${j.peer.display_name} (${j.peer.dest_hash.slice(0, 10)}...) added.`
          : `${j.peer.display_name} (${j.peer.dest_hash.slice(0, 10)}...) eklendi.`
      );
      fetchRns();
    } catch (e: unknown) {
      setErrNote(String(e));
    }
  };

  const addSelfPeerLoopback = async () => {
    if (!rns?.identity) return;
    const r = await fetch('/api/rns/peer', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...rns.identity, endpoint_url: `${location.protocol}//${location.host}` }),
    });
    if (r.ok) {
      setDestHash(rns.identity.dest_hash);
      setStatusNote(isEn ? 'Loopback self-peer added.' : 'Yerel test eşi eklendi.');
      fetchRns();
    }
  };

  const sendLxmf = async () => {
    setErrNote('');
    setStatusNote('');
    if (!destHash.trim()) {
      setErrNote(isEn ? 'Select or add a peer dest_hash first' : 'Önce hedef RNS eş adresini seçin');
      return;
    }
    const r = await fetch('/api/rns/send', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        dest_hash: destHash.trim(),
        title: msgTitle,
        content: msgText,
        voice_c2_b64: voiceC2?.c2_b64 || undefined,
        deliver_now: deliverNow,
        peer_pin: peerPin.trim() || undefined,
      }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok || !j.ok) {
      setErrNote(j.error || (isEn ? 'Failed to send LXMF' : 'LXMF gönderilemedi'));
      return;
    }
    setMsgText('');
    setVoiceC2(null);
    setStatusNote(
      j.item.status === 'delivered'
        ? (isEn ? 'Delivered immediately (X25519 + Ed25519).' : 'Şifreli olarak anında teslim edildi.')
        : (isEn ? 'Target offline — stored in LXMF outbox queue.' : 'Hedef çevrimdışı — LXMF kuyruğuna alındı (Store-and-Forward).'),
    );
    fetchRns();
  };

  const flushOutbox = async () => {
    setErrNote('');
    const r = await fetch('/api/rns/flush', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ peer_pin: peerPin.trim() || undefined }),
    });
    const j = await r.json().catch(() => ({}));
    setStatusNote(
      isEn ? `Store-and-Forward flushed: ${j.delivered || 0}/${j.attempted || 0} delivered` : `Kuyruk tarandı: ${j.delivered || 0}/${j.attempted || 0} teslim edildi`,
    );
    fetchRns();
  };

  const playVoiceItem = async (item: RnsInboxItem) => {
    if (!item.voice_c2_b64) return;
    setPlayingId(item.msg_id);
    try {
      const r = await fetch('/api/rns/voice/decode', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ c2_b64: item.voice_c2_b64 }),
      });
      const j = await r.json();
      if (j.ok && j.wav_data_uri) {
        const audio = new Audio(j.wav_data_uri);
        audio.onended = () => setPlayingId(null);
        await audio.play();
        return;
      }
    } catch {}
    setPlayingId(null);
  };

  return (
    <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-2.5">
        <div className="flex items-center gap-2">
          <Lock className="h-5 w-5 text-[#a78bfa]" />
          <div>
            <div className="flex items-center gap-2">
              <h3 className="font-bold text-sm text-[#f8fafc]">
                {isEn ? 'Reticulum (RNS) + LXMF Store-and-Forward & 2.4 kbps Voice' : 'Reticulum (RNS) + LXMF Store-and-Forward & 2.4 kbps Ses Köprüsü'}
              </h3>
              {rns?.identity && (
                <span className="rounded border border-[#8b5cf6]/40 bg-[#8b5cf6]/15 px-2 py-0.5 font-mono text-[10px] text-[#c4b5fd]">
                  <KeyRound className="inline h-3 w-3 mr-1" />&lt;{rns.identity.dest_hash}&gt;
                </span>
              )}
            </div>
            <p className="text-[11px] text-[#94a3b8]">
              {isEn
                ? 'X25519 + ChaCha20-Poly1305 encrypted offline-queued delivery + 2400 bps Codec2-grade LPC speech bridge.'
                : 'X25519 + ChaCha20-Poly1305 şifreli çevrimdışı kuyruk teslimatı + 2400 bps ultra düşük bant ses sıkıştırma.'}
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={copyIdentityCard}
            className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[11px] font-semibold text-[#cbd5e1]"
          >
            <Copy className="inline h-3 w-3 mr-1" />{copiedId ? (isEn ? 'Copied!' : 'Kopyalandı!') : (isEn ? 'Copy ID Card' : 'Kimlik Kartı Kopyala')}
          </button>
          <button
            type="button"
            onClick={() => setShowPeerForm((v) => !v)}
            className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1.5 text-[11px] font-bold text-[#7bd0ff]"
          >
            <UserPlus className="inline h-3 w-3 mr-1" />{isEn ? 'Add Peer' : 'Eş Ekle'}
          </button>
          <button
            type="button"
            onClick={flushOutbox}
            className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1.5 text-[11px] font-bold text-[#56e5a9]"
          >
            <RefreshCw className="inline h-3 w-3 mr-1" />{isEn ? 'Flush Queue' : 'Kuyruğu İlet'} ({rns?.stats.queued || 0})
          </button>
        </div>
      </div>

      {showPeerForm && (
        <div className="rounded border border-[#334155] bg-[#0b1120] p-3 space-y-2 text-xs">
          <div className="flex items-center justify-between">
            <span className="font-semibold text-[#cbd5e1]">
              {isEn ? 'Paste peer ID Card JSON exported from another SIĞINAK node:' : 'Başka bir SIĞINAK cihazından kopyalanan Kimlik Kartı JSONunu yapıştırın:'}
            </span>
            <button type="button" onClick={addSelfPeerLoopback} className="text-[11px] text-[#f59e0b] underline">
              {isEn ? '+ Add Own Node (Loopback Test)' : '+ Kendi Düğümümü Ekle (Test)'}
            </button>
          </div>
          <div className="flex gap-2">
            <input
              value={peerJson}
              onChange={(e) => setPeerJson(e.target.value)}
              placeholder='{"dest_hash":"...","display_name":"...","x25519_pub_b64":"...","ed25519_pub_b64":"...","endpoint_url":"http://192.168.1.20:8080"}'
              className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-mono text-[11px] text-[#f8fafc]"
            />
            <button type="button" onClick={importPeerJson} className="rounded bg-[#38bdf8] px-3 py-1.5 text-xs font-bold text-[#0b1120]">
              {isEn ? 'Save' : 'Kaydet'}
            </button>
          </div>
        </div>
      )}

      {(errNote || statusNote) && (
        <div className="text-xs space-y-1">
          {errNote && <div className="rounded border border-[#dc2626]/50 bg-[#7f1d1d]/25 px-2.5 py-1.5 text-[#fca5a5]">{errNote}</div>}
          {statusNote && <div className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2.5 py-1.5 text-[#56e5a9]">{statusNote}</div>}
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
        {/* Compose + Voice 2400bps */}
        <div className="lg:col-span-6 space-y-2 rounded border border-[#1e293b] bg-[#0b1120] p-3">
          <div className="grid grid-cols-2 gap-2 text-xs">
            <select
              value={destHash}
              onChange={(e) => setDestHash(e.target.value)}
              className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 text-xs text-[#f8fafc]"
            >
              <option value="">{isEn ? '-- Select Recipient Node --' : '-- Alıcı Eş Seçin --'}</option>
              {(rns?.peers || []).map((p) => (
                <option key={p.dest_hash} value={p.dest_hash}>
                  {p.display_name} (&lt;{p.dest_hash.slice(0, 10)}&gt;)
                </option>
              ))}
            </select>
            <input
              value={peerPin}
              onChange={(e) => setPeerPin(e.target.value)}
              placeholder={isEn ? 'Optional Peer LAN PIN' : 'Hedef LAN PIN (isteğe bağlı)'}
              className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 font-mono text-xs text-[#7bd0ff]"
            />
          </div>
          <div className="flex gap-2">
            <input
              value={msgTitle}
              onChange={(e) => setMsgTitle(e.target.value)}
              placeholder={isEn ? 'Subject' : 'Başlık'}
              className="w-28 rounded border border-[#334155] bg-[#111827] px-2 py-1.5 text-xs text-[#cbd5e1]"
            />
            <input
              value={msgText}
              onChange={(e) => setMsgText(e.target.value)}
              placeholder={isEn ? 'Encrypted store-and-forward message...' : 'Şifreli store-and-forward mesaj yazın...'}
              className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-xs text-[#f8fafc]"
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
            <div className="flex items-center gap-2">
              {!recording ? (
                <button
                  type="button"
                  onClick={startRecording}
                  className="rounded border border-[#8b5cf6]/50 bg-[#8b5cf6]/15 px-2.5 py-1.5 text-xs font-semibold text-[#c4b5fd]"
                >
                  <Mic className="inline h-3.5 w-3.5 mr-1" />{isEn ? '2.4kbps Voice' : '2.4kbps Ses Kaydet'}
                </button>
              ) : (
                <button
                  type="button"
                  onClick={stopRecording}
                  className="rounded bg-[#dc2626] px-2.5 py-1.5 text-xs font-bold text-white animate-pulse"
                >
                  <Square className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Stop & Compress' : 'Durdur & Sıkıştır'}
                </button>
              )}
              {voiceC2 && (
                <span className="font-mono text-[10px] text-[#56e5a9]">
                  <Volume2 className="inline h-3 w-3 mr-0.5" />
                  {voiceC2.wav_bytes}B → {voiceC2.c2_bytes}B ({Math.round(voiceC2.wav_bytes / Math.max(1, voiceC2.c2_bytes))}×)
                </span>
              )}
            </div>

            <div className="flex items-center gap-2">
              <label className="flex items-center gap-1 text-[11px] text-[#cbd5e1]">
                <input type="checkbox" checked={deliverNow} onChange={(e) => setDeliverNow(e.target.checked)} />
                {isEn ? 'Try Immediate' : 'Anında Dene'}
              </label>
              <button
                type="button"
                onClick={sendLxmf}
                className="rounded bg-[#8b5cf6] px-3 py-1.5 text-xs font-bold text-white hover:bg-[#7c3aed]"
              >
                <Send className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Send LXMF' : 'LXMF Gönder'}
              </button>
            </div>
          </div>
        </div>

        {/* Inbox + Outbox */}
        <div className="lg:col-span-6 space-y-2 rounded border border-[#1e293b] bg-[#0b1120] p-3">
          <div className="flex items-center justify-between text-xs font-bold text-[#f8fafc]">
            <span>{isEn ? 'Encrypted Inbox' : 'Şifreli Gelen Kutusu'} ({rns?.stats.inbox_count || 0})</span>
            <span className="font-mono text-[10px] text-[#94a3b8]">
              Outbox: {rns?.stats.queued || 0} {isEn ? 'queued' : 'kuyrukta'} / {rns?.stats.delivered || 0} {isEn ? 'sent' : 'iletildi'}
            </span>
          </div>
          <div className="max-h-36 overflow-y-auto space-y-1.5">
            {(rns?.inbox || []).length === 0 ? (
              <p className="text-[11px] text-[#94a3b8]">
                {isEn ? 'No LXMF messages decrypted yet.' : 'Henüz çözülmüş LXMF mesajı yok.'}
              </p>
            ) : (
              rns!.inbox.map((m) => (
                <div key={m.msg_id} className="rounded border border-[#1e293b] bg-[#111827] px-2.5 py-1.5 text-xs space-y-1">
                  <div className="flex items-center justify-between font-mono text-[10px] text-[#c4b5fd]">
                    <span>{m.source_name} ({m.title})</span>
                    {m.signature_valid && (
                      <span className="text-[#56e5a9]"><CheckCircle2 className="inline h-3 w-3 mr-0.5" />Ed25519 OK</span>
                    )}
                  </div>
                  <div className="text-[#e2e8f0]">{m.content}</div>
                  {m.voice_c2_bytes > 0 && (
                    <button
                      type="button"
                      onClick={() => playVoiceItem(m)}
                      className="rounded border border-[#56e5a9]/40 bg-[#10b981]/15 px-2 py-0.5 text-[10px] font-bold text-[#56e5a9]"
                    >
                      <Play className="inline h-2.5 w-2.5 mr-1" />
                      {playingId === m.msg_id ? (isEn ? 'Playing...' : 'Çalınıyor...') : (isEn ? `Play 2.4kbps (${m.voice_c2_bytes}B)` : `2.4kbps Sesi Dinle (${m.voice_c2_bytes}B)`)}
                    </button>
                  )}
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

