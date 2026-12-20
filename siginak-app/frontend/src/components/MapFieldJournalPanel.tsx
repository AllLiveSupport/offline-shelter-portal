import { useEffect, useRef, useState } from 'react';
import {
  Camera, Compass, Download, Eraser, MapPin, Mic, Pencil, QrCode,
  Radio, Save, Square, Trash2, Upload
} from 'lucide-react';
import { QrCanvas } from './QrCanvas';
import { downsampleAndEncodeWav } from './OfflineVoiceMic';
import type { MapJournalEntry } from '../types';

function computeSolarAzimuthDeg(date: Date, latDeg: number, lonDeg: number): { azimuthDeg: number; elevationDeg: number; cardinal: string } {
  const rad = Math.PI / 180;
  const start = new Date(date.getFullYear(), 0, 0);
  const diff = date.getTime() - start.getTime();
  const dayOfYear = Math.floor(diff / 86400000);
  const utcHours = date.getUTCHours() + date.getUTCMinutes() / 60 + date.getUTCSeconds() / 3600;
  const eqTime = 229.18 * (0.000075 + 0.001868 * Math.cos((2 * Math.PI / 365) * dayOfYear) - 0.032077 * Math.sin((2 * Math.PI / 365) * dayOfYear));
  const decl = 23.44 * rad * Math.sin(((2 * Math.PI) / 365) * (dayOfYear - 81));
  const trueSolarMin = (utcHours * 60 + eqTime + 4 * lonDeg + 1440) % 1440;
  const hourAngleDeg = trueSolarMin / 4 < 0 ? trueSolarMin / 4 + 180 : trueSolarMin / 4 - 180;
  const ha = hourAngleDeg * rad;
  const lat = latDeg * rad;
  const cosZen = Math.sin(lat) * Math.sin(decl) + Math.cos(lat) * Math.cos(decl) * Math.cos(ha);
  const zen = Math.acos(Math.max(-1, Math.min(1, cosZen)));
  const elDeg = 90 - zen / rad;
  const sinAz = -Math.sin(ha) * Math.cos(decl) / Math.max(0.001, Math.sin(zen));
  const cosAz = (Math.sin(decl) - Math.sin(lat) * cosZen) / (Math.max(0.001, Math.cos(lat)) * Math.max(0.001, Math.sin(zen)));
  let azDeg = Math.atan2(sinAz, cosAz) / rad;
  if (azDeg < 0) azDeg += 360;
  const dirs = ['K', 'KD', 'D', 'GD', 'G', 'GB', 'B', 'KB'];
  const cardinal = dirs[Math.round(azDeg / 45) % 8];
  return { azimuthDeg: Math.round(azDeg * 10) / 10, elevationDeg: Math.round(elDeg * 10) / 10, cardinal };
}

export function MapFieldJournalPanel({
  isEn,
  hasWhisper,
  onOpenMapPin,
  onChanged,
}: {
  isEn: boolean;
  hasWhisper?: boolean;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
  onChanged?: () => void;
}) {
  const [entries, setEntries] = useState<MapJournalEntry[]>([]);
  const [title, setTitle] = useState('');
  const [note, setNote] = useState('');
  const [category, setCategory] = useState('observation');
  const [author, setAuthor] = useState('');
  const [latStr, setLatStr] = useState('41.0151');
  const [lonStr, setLonStr] = useState('28.9795');
  const [photoDataUrl, setPhotoDataUrl] = useState<string | null>(null);
  const [audioDataUrl, setAudioDataUrl] = useState<string | null>(null);
  const [useCompass, setUseCompass] = useState(false);
  const [bearingDeg, setBearingDeg] = useState<number>(180);
  const [saving, setSaving] = useState(false);
  const [msg, setMsg] = useState('');
  const [qrEntry, setQrEntry] = useState<MapJournalEntry | null>(null);

  // Voice recording for map pin audio attachment + optional Whisper STT
  const [recActive, setRecActive] = useState(false);
  const recChunksRef = useRef<Float32Array[]>([]);
  const recStreamRef = useRef<MediaStream | null>(null);
  const recCtxRef = useRef<AudioContext | null>(null);
  const recProcRef = useRef<ScriptProcessorNode | null>(null);
  const recRateRef = useRef(48000);

  // Freehand canvas tactical sketch
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const drawingRef = useRef(false);
  const [penColor, setPenColor] = useState('#f59e0b');
  const [hasSketch, setHasSketch] = useState(false);

  const loadEntries = async () => {
    try {
      const r = await fetch('/api/field/map-journal');
      if (r.ok) {
        const j = await r.json();
        setEntries(j.entries || []);
      }
    } catch {}
  };

  useEffect(() => {
    loadEntries();
    initCanvas();
  }, []);

  const initCanvas = () => {
    const c = canvasRef.current;
    if (!c) return;
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.fillStyle = '#070b16';
    ctx.fillRect(0, 0, c.width, c.height);
    ctx.strokeStyle = 'rgba(56,189,248,0.14)';
    ctx.lineWidth = 1;
    for (let x = 25; x < c.width; x += 25) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, c.height);
      ctx.stroke();
    }
    for (let y = 25; y < c.height; y += 25) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(c.width, y);
      ctx.stroke();
    }
    setHasSketch(false);
  };

  const getCanvasXY = (ev: React.PointerEvent<HTMLCanvasElement>) => {
    const c = canvasRef.current!;
    const rect = c.getBoundingClientRect();
    return {
      x: ((ev.clientX - rect.left) / rect.width) * c.width,
      y: ((ev.clientY - rect.top) / rect.height) * c.height,
    };
  };

  const onCanvasDown = (ev: React.PointerEvent<HTMLCanvasElement>) => {
    const c = canvasRef.current;
    if (!c) return;
    const ctx = c.getContext('2d');
    if (!ctx) return;
    drawingRef.current = true;
    const { x, y } = getCanvasXY(ev);
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.strokeStyle = penColor;
    ctx.lineWidth = penColor === '#070b16' ? 14 : 3;
    ctx.lineCap = 'round';
    setHasSketch(true);
  };

  const onCanvasMove = (ev: React.PointerEvent<HTMLCanvasElement>) => {
    if (!drawingRef.current) return;
    const c = canvasRef.current;
    const ctx = c?.getContext('2d');
    if (!ctx || !c) return;
    const { x, y } = getCanvasXY(ev);
    ctx.lineTo(x, y);
    ctx.stroke();
  };

  const onCanvasUp = () => {
    drawingRef.current = false;
  };

  const handlePhotoPick = (f: File | undefined) => {
    if (!f) return;
    const r = new FileReader();
    r.onload = () => {
      const img = new Image();
      img.onload = () => {
        const c = document.createElement('canvas');
        const sc = Math.min(1, 960 / img.width);
        c.width = img.width * sc;
        c.height = img.height * sc;
        c.getContext('2d')?.drawImage(img, 0, 0, c.width, c.height);
        setPhotoDataUrl(c.toDataURL('image/jpeg', 0.78));
      };
      img.src = String(r.result || '');
    };
    r.readAsDataURL(f);
  };

  const toggleVoiceMemo = async () => {
    if (recActive) {
      setRecActive(false);
      try { recProcRef.current?.disconnect(); } catch {}
      try { recStreamRef.current?.getTracks().forEach((t) => t.stop()); } catch {}
      try { void recCtxRef.current?.close(); } catch {}
      const chunks = recChunksRef.current.slice();
      recChunksRef.current = [];
      if (!chunks.length) return;
      const wavUrl = downsampleAndEncodeWav(chunks, recRateRef.current, 16000);
      setAudioDataUrl(wavUrl);
      if (hasWhisper) {
        try {
          const r = await fetch('/api/audio/transcribe', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ audio_data: wavUrl, language: isEn ? 'en' : 'tr' }),
          });
          const j = await r.json();
          if (r.ok && j?.text) {
            setNote((prev) => (prev ? `${prev}\n${j.text}` : j.text));
          }
        } catch {}
      }
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true } });
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const ctx = new Ctx();
      recRateRef.current = ctx.sampleRate || 48000;
      const src = ctx.createMediaStreamSource(stream);
      const proc = ctx.createScriptProcessor(4096, 1, 1);
      recChunksRef.current = [];
      proc.onaudioprocess = (ev) => {
        recChunksRef.current.push(new Float32Array(ev.inputBuffer.getChannelData(0)));
      };
      src.connect(proc);
      const gain = ctx.createGain();
      gain.gain.value = 0;
      proc.connect(gain);
      gain.connect(ctx.destination);
      recStreamRef.current = stream;
      recCtxRef.current = ctx;
      recProcRef.current = proc;
      setRecActive(true);
    } catch {
      setMsg(isEn ? 'Microphone unavailable.' : 'Mikrofon erişimi sağlanamadı.');
    }
  };

  const solar = computeSolarAzimuthDeg(new Date(), Number(latStr) || 41.0, Number(lonStr) || 29.0);

  const fillBrowserGps = () => {
    if (!navigator.geolocation) return;
    navigator.geolocation.getCurrentPosition(
      (p) => {
        setLatStr(p.coords.latitude.toFixed(5));
        setLonStr(p.coords.longitude.toFixed(5));
      },
      () => setMsg(isEn ? 'No GPS signal; use Sun Compass fallback.' : 'GPS alınamadı; Güneş Pusulası yedek moduyla yön işaretleyin.')
    );
  };

  const saveEntry = async () => {
    const la = Number(latStr);
    const lo = Number(lonStr);
    if (!Number.isFinite(la) || !Number.isFinite(lo)) {
      setMsg(isEn ? 'Enter valid lat/lon coordinates.' : 'Geçerli enlem ve boylam girin.');
      return;
    }
    setSaving(true);
    setMsg('');
    try {
      const sketchUrl = hasSketch && canvasRef.current ? canvasRef.current.toDataURL('image/png') : undefined;
      const r = await fetch('/api/field/map-journal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          title: title.trim() || (isEn ? 'Field Map Note' : 'Harita Saha Kaydı'),
          note: note.trim(),
          category,
          lat: la,
          lon: lo,
          author: author.trim() || 'Operatör',
          source: useCompass ? 'sun_compass' : 'local',
          bearing_deg: useCompass ? bearingDeg : undefined,
          compass_method: useCompass ? `solar_azimuth_${solar.azimuthDeg}deg` : undefined,
          photo_data_url: photoDataUrl || undefined,
          sketch_data_url: sketchUrl,
          audio_wav_b64: audioDataUrl || undefined,
        }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        setEntries(j.entries || []);
        setTitle('');
        setNote('');
        setPhotoDataUrl(null);
        setAudioDataUrl(null);
        initCanvas();
        setMsg(isEn ? 'Saved to disk & ready for GPX/KML/CoT!' : 'Harita saha kaydı diske kaydedildi ve GPX/KML/ATAK CoT dışa aktarıma hazır!');
        onChanged?.();
      } else {
        setMsg(j.error || 'Error');
      }
    } finally {
      setSaving(false);
    }
  };

  const deleteEntry = async (id: string) => {
    const r = await fetch('/api/field/map-journal', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ delete_id: id }),
    });
    const j = await r.json();
    if (j?.ok) {
      setEntries(j.entries || []);
      onChanged?.();
    }
  };

  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-bold text-[#f8fafc] flex items-center gap-2">
              <MapPin className="h-4 w-4 text-[#f59e0b]" />
              {isEn ? 'Map Field Journal (Voice, Photo, Sketch & Sun Compass)' : 'Harita Üzerinde Saha Günlüğü (Ses, Fotoğraf, Kroki & Güneş Pusulası)'}
            </h3>
            <p className="text-xs text-[#94a3b8]">
              {isEn ? 'Attach audio memos, tactical sketches, photos or sun-compass bearings to coordinates and share via QR, GPX, KML or ATAK CoT.' : 'Koordinatlara sesli kayıt, fotoğraf, elle kroki ve GPS olmadan güneş pusulası kerterizi ekleyin; QR, GPX, KML veya ATAK CoT olarak paylaşın.'}
            </p>
          </div>
          <div className="flex flex-wrap gap-1.5 text-xs">
            <a href="/api/field/map-journal/export.gpx" className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 font-bold text-[#7bd0ff]">
              <Download className="inline h-3 w-3 mr-1" />GPX
            </a>
            <a href="/api/field/map-journal/export.kml" className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1 font-bold text-[#56e5a9]">
              <Download className="inline h-3 w-3 mr-1" />KML
            </a>
            <a href="/api/field/map-journal/export.cot" className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2.5 py-1 font-bold text-[#ffc174]">
              <Radio className="inline h-3 w-3 mr-1" />ATAK CoT
            </a>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
          <div className="space-y-2.5 text-xs">
            <div className="grid grid-cols-2 gap-2">
              <input value={title} onChange={(e) => setTitle(e.target.value)} placeholder={isEn ? 'Pin Title (e.g. Safe Water Well)' : 'Başlık (örn. Güvenli Su Kuyusu)'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <select value={category} onChange={(e) => setCategory(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]">
                <option value="observation">{isEn ? 'Observation / Note' : 'Gözlem / Not'}</option>
                <option value="water">{isEn ? 'Water / Supply' : 'Su / İkmal Kaynağı'}</option>
                <option value="shelter">{isEn ? 'Safe Shelter / Camp' : 'Güvenli Sığınak / Kamp'}</option>
                <option value="hazard">{isEn ? 'Hazard / Road Blocked' : 'Tehlike / Yol Kapalı'}</option>
                <option value="medical">{isEn ? 'Medical / Casualty' : 'Tıbbi / Yaralı Noktası'}</option>
              </select>
            </div>
            <div className="grid grid-cols-3 gap-2">
              <input value={latStr} onChange={(e) => setLatStr(e.target.value)} placeholder="Lat (41.015)" className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 font-mono text-[#7bd0ff]" />
              <input value={lonStr} onChange={(e) => setLonStr(e.target.value)} placeholder="Lon (28.979)" className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 font-mono text-[#7bd0ff]" />
              <button type="button" onClick={fillBrowserGps} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 font-semibold text-[#cbd5e1] hover:border-[#38bdf8]">
                📍 GPS Al
              </button>
            </div>
            <input value={author} onChange={(e) => setAuthor(e.target.value)} placeholder={isEn ? 'Author / Team callsign' : 'Yazar / Ekip çağrı kodu'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
            <textarea value={note} onChange={(e) => setNote(e.target.value)} rows={3} placeholder={isEn ? 'Detailed field observation (dictate or type)...' : 'Saha notu / durum detayı (sesli veya yazılı)...'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />

            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={toggleVoiceMemo}
                className={`rounded border px-2.5 py-1.5 font-bold ${recActive ? 'border-[#ef4444] bg-[#7f1d1d] text-[#fecaca] animate-pulse' : 'border-[#334155] bg-[#0b1120] text-[#ffc174] hover:border-[#f59e0b]'}`}
              >
                {recActive ? <><Square className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Stop Voice' : 'Ses Kaydını Bitir'}</> : <><Mic className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Attach Voice Audio' : 'Sesli Not Ekle'}</>}
              </button>
              <label className="cursor-pointer rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-semibold text-[#7bd0ff] hover:border-[#38bdf8]">
                <Camera className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Photo' : 'Fotoğraf Ekle'}
                <input type="file" accept="image/*" capture="environment" className="hidden" onChange={(e) => handlePhotoPick(e.target.files?.[0])} />
              </label>
              <button
                type="button"
                onClick={() => setUseCompass((v) => !v)}
                className={`rounded border px-2.5 py-1.5 font-semibold ${useCompass ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
              >
                <Compass className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'No-GPS Sun Compass' : 'GPS Yok: Güneş Pusulası'}
              </button>
            </div>

            {useCompass && (
              <div className="rounded border border-[#f59e0b]/40 bg-[#0b1120] p-2.5 space-y-1.5">
                <div className="flex justify-between font-mono text-[11px] text-[#ffc174]">
                  <span>{isEn ? 'Live Sun Azimuth:' : 'Güneş Gerçek Azimutu:'} <b>{solar.azimuthDeg}° ({solar.cardinal})</b></span>
                  <span>{isEn ? 'Elev:' : 'Yükselti:'} {solar.elevationDeg}°</span>
                </div>
                <p className="text-[11px] text-[#94a3b8]">
                  {isEn
                    ? 'Point the clock hour-hand toward the sun (or bisect a stick shadow) to orient North, then dial target bearing below:'
                    : 'Düz çubuk gölgesinin 15 dk içindeki hareketi Doğu yönünü verir veya güneşe bakarak azimut açısını hizalayın; hedef yönünü seçin:'}
                </p>
                <div className="flex items-center gap-2">
                  <input type="range" min={0} max={359} value={bearingDeg} onChange={(e) => setBearingDeg(Number(e.target.value))} className="flex-1" />
                  <span className="font-mono font-bold text-[#7bd0ff]">{bearingDeg}°</span>
                </div>
              </div>
            )}

            {audioDataUrl && (
              <div className="flex items-center gap-2 rounded border border-[#10b981]/40 bg-[#0b1120] p-2">
                <audio controls src={audioDataUrl} className="h-8 flex-1" />
                <button type="button" onClick={() => setAudioDataUrl(null)} className="text-[#fca5a5]"><Trash2 className="h-3.5 w-3.5" /></button>
              </div>
            )}
            {photoDataUrl && (
              <div className="flex items-center gap-2">
                <img src={photoDataUrl} alt="preview" className="h-16 w-24 rounded object-cover border border-[#334155]" />
                <button type="button" onClick={() => setPhotoDataUrl(null)} className="text-[11px] text-[#fca5a5]">Kaldır</button>
              </div>
            )}
          </div>

          <div className="space-y-2 text-xs">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[#cbd5e1] flex items-center gap-1.5">
                <Pencil className="h-3.5 w-3.5 text-[#f59e0b]" />{isEn ? 'Tactical Region Sketch Canvas' : 'Saha Bölge / Bina Krokisi Çizimi'}
              </span>
              <div className="flex items-center gap-1.5">
                {['#f59e0b', '#ef4444', '#38bdf8', '#10b981', '#ffffff'].map((c) => (
                  <button
                    key={c}
                    type="button"
                    onClick={() => setPenColor(c)}
                    style={{ backgroundColor: c }}
                    className={`h-4 w-4 rounded-full border ${penColor === c ? 'border-white scale-110' : 'border-[#334155]'}`}
                    title={c}
                  />
                ))}
                <button type="button" onClick={initCanvas} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#cbd5e1]">
                  <Eraser className="inline h-3 w-3 mr-0.5" />{isEn ? 'Clear' : 'Temizle'}
                </button>
              </div>
            </div>
            <canvas
              ref={canvasRef}
              width={480}
              height={240}
              onPointerDown={onCanvasDown}
              onPointerMove={onCanvasMove}
              onPointerUp={onCanvasUp}
              onPointerLeave={onCanvasUp}
              className="w-full touch-none rounded-lg border border-[#334155] bg-[#070b16] cursor-crosshair"
            />
            <button
              type="button"
              disabled={saving}
              onClick={saveEntry}
              className="w-full rounded-lg bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
            >
              <Save className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Save Field Journal Pin to Disk' : 'Harita Saha Günlüğüne Kaydet'}
            </button>
            {msg && <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2.5 py-1 text-[11px] text-[#56e5a9]">{msg}</div>}
          </div>
        </div>
      </div>

      {/* Saved Journal Entries */}
      <div className="tactical-panel rounded-xl p-4 space-y-2.5">
        <div className="flex items-center justify-between text-xs font-bold text-[#f8fafc]">
          <span>{isEn ? `Saved Field Pins (${entries.length})` : `Kayıtlı Harita Saha Günlüğü (${entries.length})`}</span>
        </div>
        <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
          {entries.map((e) => (
            <div key={e.id} className="rounded-lg border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-2">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="font-bold text-[#ffc174]">{e.title}</div>
                  <div className="font-mono text-[10px] text-[#7bd0ff]">
                    📍 {e.lat.toFixed(5)}, {e.lon.toFixed(5)} • {e.category}
                    {e.bearing_deg != null ? ` • 🧭 ${e.bearing_deg}°` : ''}
                  </div>
                </div>
                <div className="flex gap-1">
                  {onOpenMapPin && (
                    <button type="button" onClick={() => onOpenMapPin(e.lat, e.lon, e.title)} className="rounded border border-[#38bdf8]/40 px-2 py-0.5 text-[10px] text-[#7bd0ff]">
                      {isEn ? 'Map' : 'Harita'}
                    </button>
                  )}
                  <button type="button" onClick={() => setQrEntry(qrEntry?.id === e.id ? null : e)} className="rounded border border-[#334155] px-2 py-0.5 text-[10px] text-[#cbd5e1]">
                    <QrCode className="inline h-3 w-3" /> QR
                  </button>
                  <button type="button" onClick={() => deleteEntry(e.id)} className="rounded border border-[#dc2626]/40 px-1.5 py-0.5 text-[10px] text-[#fca5a5]">
                    <Trash2 className="inline h-3 w-3" />
                  </button>
                </div>
              </div>
              {e.note && <p className="text-[#cbd5e1] whitespace-pre-wrap">{e.note}</p>}
              <div className="flex flex-wrap gap-2">
                {e.photo_data_url && <img src={e.photo_data_url} alt={e.title} className="h-24 rounded border border-[#334155] object-cover" />}
                {e.sketch_data_url && <img src={e.sketch_data_url} alt="sketch" className="h-24 rounded border border-[#f59e0b]/40 object-contain bg-[#070b16]" />}
              </div>
              {e.audio_wav_b64 && <audio controls src={e.audio_wav_b64} className="w-full h-8" />}
              {qrEntry?.id === e.id && (
                <div className="flex items-center gap-3 rounded border border-[#334155] bg-[#111827] p-2">
                  <QrCanvas
                    value={`geo:${e.lat.toFixed(5)},${e.lon.toFixed(5)}?q=${encodeURIComponent(e.title)}`}
                    size={96}
                  />
                  <div className="text-[10px] text-[#94a3b8] space-y-1">
                    <div className="font-bold text-[#f8fafc]">{isEn ? 'Offline Geo URI QR' : 'Çevrimdışı Konum & Not QR'}</div>
                    <div>geo:{e.lat.toFixed(5)},{e.lon.toFixed(5)}</div>
                  </div>
                </div>
              )}
            </div>
          ))}
          {entries.length === 0 && (
            <div className="col-span-full rounded border border-dashed border-[#334155] p-6 text-center text-xs text-[#94a3b8]">
              {isEn ? 'No field map journal records yet.' : 'Henüz harita saha kaydı oluşturulmadı.'}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

