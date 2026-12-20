import { useEffect, useMemo, useRef, useState } from 'react';
import { Camera, Compass, Eye, FileAudio, Mic, MicOff, Moon, Play, Radio, RotateCcw, Sun, Volume2 } from 'lucide-react';

const MORSE_REV: Record<string, string> = {
  '.-': 'A', '-...': 'B', '-.-.': 'C', '-..': 'D', '.': 'E',
  '..-.': 'F', '--.': 'G', '....': 'H', '..': 'I', '.---': 'J',
  '-.-': 'K', '.-..': 'L', '--': 'M', '-.': 'N', '---': 'O',
  '.--.': 'P', '--.-': 'Q', '.-.': 'R', '...': 'S', '-': 'T',
  '..-': 'U', '...-': 'V', '.--': 'W', '-..-': 'X', '-.--': 'Y',
  '--..': 'Z', '-----': '0', '.----': '1', '..---': '2', '...--': '3',
  '....-': '4', '.....': '5', '-....': '6', '--...': '7', '---..': '8',
  '----.': '9', '.-.-.-': '.', '--..--': ',', '..--..': '?', '-..-.': '/',
  '-....-': '-', '.--.-.': '@',
};

function decodeMorseStringClient(code: string): string {
  return code
    .trim()
    .split(/\s+/)
    .map((tok) => (tok === '/' ? ' ' : (MORSE_REV[tok] || (tok ? '?' : ''))))
    .join('');
}

function goertzelMag(buf: Float32Array, sampleRate: number, freqHz: number): number {
  const n = buf.length;
  if (n < 16) return 0;
  const omega = (2 * Math.PI * freqHz) / sampleRate;
  const coeff = 2 * Math.cos(omega);
  let q0 = 0;
  let q1 = 0;
  let q2 = 0;
  for (let i = 0; i < n; i++) {
    const hann = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / (n - 1));
    q0 = coeff * q1 - q2 + buf[i] * hann;
    q2 = q1;
    q1 = q0;
  }
  const power = Math.max(0, q1 * q1 + q2 * q2 - q1 * q2 * coeff);
  return Math.sqrt(power) / (n * 0.25);
}

function computeSolarLocal(lat: number, lon: number, tsSec: number) {
  const jd = tsSec / 86400 + 2440587.5;
  const n = jd - 2451545.0;
  const meanLon = (((280.46 + 0.9856474 * n) % 360) + 360) % 360;
  const g = ((((357.528 + 0.9856003 * n) % 360) + 360) % 360) * (Math.PI / 180);
  const eclLon = (((meanLon + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) % 360) + 360) % 360;
  const ecl = eclLon * (Math.PI / 180);
  const eps = (23.439 - 0.0000004 * n) * (Math.PI / 180);
  const decl = Math.asin(Math.sin(eps) * Math.sin(ecl));
  const raDeg = ((Math.atan2(Math.cos(eps) * Math.sin(ecl), Math.cos(ecl)) * 180) / Math.PI + 360) % 360;
  let dRa = meanLon - raDeg;
  if (dRa > 180) dRa -= 360;
  if (dRa < -180) dRa += 360;
  const eotMin = 4 * dRa;
  const utcMin = (((tsSec % 86400) + 86400) % 86400) / 60;
  const solarMin = (((utcMin + 4 * lon + eotMin) % 1440) + 1440) % 1440;
  const hRad = ((solarMin / 4 - 180) * Math.PI) / 180;
  const latR = (lat * Math.PI) / 180;
  const up = Math.sin(latR) * Math.sin(decl) + Math.cos(latR) * Math.cos(decl) * Math.cos(hRad);
  const elDeg = (Math.asin(Math.max(-1, Math.min(1, up))) * 180) / Math.PI;
  const east = -Math.cos(decl) * Math.sin(hRad);
  const north = Math.sin(decl) * Math.cos(latR) - Math.cos(decl) * Math.sin(latR) * Math.cos(hRad);
  const sunAz = ((Math.atan2(east, north) * 180) / Math.PI + 360) % 360;
  const shadowAz = (sunAz + 180) % 360;
  return { sunAz, elDeg, shadowAz };
}

interface CelestialResp {
  solar_azimuth_deg: number;
  solar_elevation_deg: number;
  shadow_true_azimuth_deg: number;
  shadow_cardinal: string;
  sun_cardinal: string;
  equation_of_time_min: number;
  solar_declination_deg: number;
  local_solar_time_hhmm: string;
  shadow_length_per_1m_stick: number | null;
  derived_facing_true_deg: number | null;
  derived_facing_cardinal: string | null;
  estimated_lat_from_polaris_deg: number | null;
  sun_phase: string;
}

const CITY_PRESETS = [
  { name: 'Ankara', lat: 39.9255, lon: 32.8663 },
  { name: 'İstanbul', lat: 41.0082, lon: 28.9784 },
  { name: 'İzmir', lat: 38.4237, lon: 27.1428 },
  { name: 'Gaziantep', lat: 37.0662, lon: 37.3833 },
  { name: 'Erzurum', lat: 39.9055, lon: 41.2658 },
  { name: 'Van', lat: 38.4891, lon: 43.4089 },
];

export function MorseAndCelestialPanel({
  isEn,
  defaultMode = 'morse',
  compact = false,
}: {
  isEn: boolean;
  defaultMode?: 'morse' | 'celestial';
  compact?: boolean;
}) {
  const [mode, setMode] = useState<'morse' | 'celestial'>(defaultMode);

  // --- Morse RX State ---
  const [rxMethod, setRxMethod] = useState<'mic' | 'cam' | 'file'>('mic');
  const [targetToneHz, setTargetToneHz] = useState<number>(700); // 0 = auto scan
  const [ditUnitMs, setDitUnitMs] = useState<number>(85);
  const [listening, setListening] = useState(false);
  const [camActive, setCamActive] = useState(false);
  const [signalLevel, setSignalLevel] = useState(0);
  const [rxActive, setRxActive] = useState(false);
  const [morseSymbols, setMorseSymbols] = useState('');
  const [rxError, setRxError] = useState('');
  const [backendResult, setBackendResult] = useState<{
    text: string;
    morse_code: string;
    detected_freq_hz: number;
    estimated_wpm: number;
    confidence: number;
  } | null>(null);

  const audioCtxRef = useRef<AudioContext | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const rafRef = useRef<number | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const ditRef = useRef(85);
  ditRef.current = ditUnitMs;
  const toneRef = useRef(700);
  toneRef.current = targetToneHz;

  const trackerRef = useRef({
    on: false,
    lastChangeMs: 0,
    noiseFloor: 0.02,
    peakFloor: 0.08,
    charCommitted: true,
    wordCommitted: true,
  });

  const pushMorseSymbol = (sym: string) => {
    setMorseSymbols((prev) => (prev + sym).slice(-480));
  };

  const stepEnvelope = (level: number, thresholdHigh: number, thresholdLow: number) => {
    const now = performance.now();
    const tr = trackerRef.current;
    const dit = Math.max(40, Math.min(250, ditRef.current));

    if (!tr.on && level >= thresholdHigh) {
      const gap = now - tr.lastChangeMs;
      tr.on = true;
      tr.lastChangeMs = now;
      if (!tr.charCommitted && gap >= dit * 2.1 && gap < dit * 5.2) {
        pushMorseSymbol(' ');
        tr.charCommitted = true;
      } else if (!tr.wordCommitted && gap >= dit * 5.2) {
        pushMorseSymbol(' / ');
        tr.charCommitted = true;
        tr.wordCommitted = true;
      }
      setRxActive(true);
    } else if (tr.on && level <= thresholdLow) {
      const dur = now - tr.lastChangeMs;
      tr.on = false;
      tr.lastChangeMs = now;
      if (dur >= 24) {
        pushMorseSymbol(dur < dit * 2.0 ? '.' : '-');
        tr.charCommitted = false;
        tr.wordCommitted = false;
      }
      setRxActive(false);
    } else if (!tr.on) {
      const idle = now - tr.lastChangeMs;
      if (!tr.charCommitted && idle >= dit * 3.0) {
        pushMorseSymbol(' ');
        tr.charCommitted = true;
      } else if (tr.charCommitted && !tr.wordCommitted && idle >= dit * 7.0) {
        pushMorseSymbol('/ ');
        tr.wordCommitted = true;
      }
    }
  };

  const stopRx = () => {
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((t) => t.stop());
      streamRef.current = null;
    }
    if (audioCtxRef.current && audioCtxRef.current.state !== 'closed') {
      audioCtxRef.current.close().catch(() => { });
      audioCtxRef.current = null;
    }
    setListening(false);
    setCamActive(false);
    setRxActive(false);
    setSignalLevel(0);
  };

  useEffect(() => () => stopRx(), []);

  const startMicRx = async () => {
    stopRx();
    setRxError('');
    try {
      if (!navigator.mediaDevices?.getUserMedia) {
        throw new Error(isEn ? 'Microphone API unavailable in this browser context.' : 'Tarayıcıda mikrofon API erişimi yok.');
      }
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
      streamRef.current = stream;
      const ctx = new AudioContext();
      audioCtxRef.current = ctx;
      const src = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 1024;
      src.connect(analyser);
      const timeBuf = new Float32Array(analyser.fftSize);

      trackerRef.current = {
        on: false,
        lastChangeMs: performance.now(),
        noiseFloor: 0.012,
        peakFloor: 0.06,
        charCommitted: true,
        wordCommitted: true,
      };
      setListening(true);

      const tick = () => {
        if (!audioCtxRef.current) return;
        analyser.getFloatTimeDomainData(timeBuf);
        const target = toneRef.current;
        let mag = 0;
        if (target > 0) {
          mag = goertzelMag(timeBuf, ctx.sampleRate, target);
        } else {
          for (const f of [600, 700, 740, 800, 900, 1000]) {
            const m = goertzelMag(timeBuf, ctx.sampleRate, f);
            if (m > mag) mag = m;
          }
        }
        const tr = trackerRef.current;
        tr.noiseFloor = Math.min(tr.noiseFloor * 0.995 + mag * 0.005, mag * 0.9 + 0.01);
        tr.peakFloor = Math.max(tr.noiseFloor * 2.5, Math.max(tr.peakFloor * 0.996, mag));
        const hi = tr.noiseFloor + (tr.peakFloor - tr.noiseFloor) * 0.45;
        const lo = tr.noiseFloor + (tr.peakFloor - tr.noiseFloor) * 0.28;
        setSignalLevel(Math.min(100, Math.round((mag / Math.max(0.05, tr.peakFloor)) * 100)));
        stepEnvelope(mag, hi, lo);
        rafRef.current = requestAnimationFrame(tick);
      };
      rafRef.current = requestAnimationFrame(tick);
    } catch (e: any) {
      setRxError(String(e?.message || e));
    }
  };

  const startCamRx = async () => {
    stopRx();
    setRxError('');
    try {
      if (!navigator.mediaDevices?.getUserMedia) {
        throw new Error(isEn ? 'Camera API unavailable.' : 'Kamera API erişimi yok.');
      }
      const stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment' } });
      streamRef.current = stream;
      if (videoRef.current) {
        videoRef.current.srcObject = stream;
        await videoRef.current.play().catch(() => { });
      }
      trackerRef.current = {
        on: false,
        lastChangeMs: performance.now(),
        noiseFloor: 60,
        peakFloor: 150,
        charCommitted: true,
        wordCommitted: true,
      };
      setCamActive(true);

      const tickCam = () => {
        const vid = videoRef.current;
        const cv = canvasRef.current;
        if (!vid || !cv || vid.readyState < 2) {
          rafRef.current = requestAnimationFrame(tickCam);
          return;
        }
        const c = cv.getContext('2d', { willReadFrequently: true });
        if (!c) return;
        c.drawImage(vid, 0, 0, cv.width, cv.height);
        // Sample center 24x24 ROI luminance (0..255)
        const roi = c.getImageData(cv.width / 2 - 12, cv.height / 2 - 12, 24, 24).data;
        let luma = 0;
        const pxCount = roi.length / 4;
        for (let i = 0; i < roi.length; i += 4) {
          luma += 0.299 * roi[i] + 0.587 * roi[i + 1] + 0.114 * roi[i + 2];
        }
        const avgLuma = luma / Math.max(1, pxCount);
        const tr = trackerRef.current;
        tr.noiseFloor = Math.min(avgLuma, tr.noiseFloor * 0.98 + avgLuma * 0.02);
        tr.peakFloor = Math.max(tr.noiseFloor + 32, Math.max(tr.peakFloor * 0.992, avgLuma));
        const hi = tr.noiseFloor + (tr.peakFloor - tr.noiseFloor) * 0.52;
        const lo = tr.noiseFloor + (tr.peakFloor - tr.noiseFloor) * 0.30;
        setSignalLevel(Math.min(100, Math.round((avgLuma / 255) * 100)));
        stepEnvelope(avgLuma, hi, lo);
        rafRef.current = requestAnimationFrame(tickCam);
      };
      rafRef.current = requestAnimationFrame(tickCam);
    } catch (e: any) {
      setRxError(String(e?.message || e));
    }
  };

  const runSelfTest700HzSos = async (playAudio: boolean) => {
    setRxError('');
    try {
      const r = await fetch('/api/sdr/morse/test-wav?text=SOS&freq_hz=700&wpm=15');
      const j = await r.json();
      if (!r.ok || !j?.wav_b64) throw new Error('test-wav failed');
      if (playAudio) {
        try {
          const aud = new Audio(`data:audio/wav;base64,${j.wav_b64}`);
          await aud.play().catch(() => { });
        } catch { }
      }
      const dr = await fetch('/api/sdr/morse/decode', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ wav_b64: j.wav_b64 }),
      });
      const dj = await dr.json();
      if (dj?.ok) {
        setBackendResult(dj);
        setMorseSymbols(dj.morse_code || '... --- ...');
      } else {
        setRxError(dj?.error || 'Decode failed');
      }
    } catch (e: any) {
      setRxError(String(e?.message || e));
    }
  };

  const handleWavFileUpload = async (file: File | null) => {
    if (!file) return;
    setRxError('');
    try {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let bin = '';
      for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
      const wav_b64 = btoa(bin);
      const r = await fetch('/api/sdr/morse/decode', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ wav_b64, target_freq_hz: targetToneHz > 0 ? targetToneHz : null }),
      });
      const j = await r.json();
      if (j?.ok) {
        setBackendResult(j);
        setMorseSymbols(j.morse_code || '');
      } else {
        setRxError(j?.error || (isEn ? 'Could not decode tone in WAV' : 'WAV içinde Mors tonu çözülemedi'));
      }
    } catch (e: any) {
      setRxError(String(e?.message || e));
    }
  };

  const decodedTextLive = useMemo(() => decodeMorseStringClient(morseSymbols), [morseSymbols]);

  // --- Celestial Solar & Polaris Compass State ---
  const [lat, setLat] = useState(39.9255);
  const [lon, setLon] = useState(32.8663);
  const [useSystemNow, setUseSystemNow] = useState(true);
  const [manualUtcIso, setManualUtcIso] = useState(() => new Date().toISOString().slice(0, 16));
  const [shadowRelDeg, setShadowRelDeg] = useState(0); // angle from operator's front to gnomon shadow
  const [polarisElDeg, setPolarisElDeg] = useState(39.9);
  const [celestial, setCelestial] = useState<CelestialResp | null>(null);

  const effectiveTsSec = useMemo(() => {
    if (useSystemNow) return Math.floor(Date.now() / 1000);
    const ms = Date.parse(manualUtcIso + (manualUtcIso.endsWith('Z') ? '' : ':00Z'));
    return Number.isFinite(ms) ? Math.floor(ms / 1000) : Math.floor(Date.now() / 1000);
  }, [useSystemNow, manualUtcIso]);

  const localSolar = useMemo(() => computeSolarLocal(lat, lon, effectiveTsSec), [lat, lon, effectiveTsSec]);

  useEffect(() => {
    let active = true;
    const qs = new URLSearchParams({
      lat: String(lat),
      lon: String(lon),
      ts_utc: String(effectiveTsSec),
      shadow_deg: String(shadowRelDeg),
      polaris_deg: String(polarisElDeg),
    });
    fetch(`/api/nav/celestial?${qs.toString()}`)
      .then((r) => r.json())
      .then((j) => {
        if (active && j?.ok && j?.nav) setCelestial(j.nav);
      })
      .catch(() => { });
    return () => { active = false; };
  }, [lat, lon, effectiveTsSec, shadowRelDeg, polarisElDeg]);

  const sunAz = celestial?.solar_azimuth_deg ?? localSolar.sunAz;
  const sunEl = celestial?.solar_elevation_deg ?? localSolar.elDeg;
  const shadowAz = celestial?.shadow_true_azimuth_deg ?? localSolar.shadowAz;
  const facingTrueDeg = celestial?.derived_facing_true_deg ?? (((shadowAz - shadowRelDeg) % 360 + 360) % 360);

  const polarPoint = (deg: number, r: number, cx = 100, cy = 100) => {
    const rad = ((deg - 90) * Math.PI) / 180;
    return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
  };
  const sunPt = polarPoint(sunAz, 74);
  const shadPt = polarPoint(shadowAz, 70);
  const facePt = polarPoint(facingTrueDeg, 80);

  return (
    <div className={`space-y-3 rounded-lg border border-[#334155] bg-[#111827] ${compact ? 'p-3 text-xs' : 'p-4'}`}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
          {mode === 'morse' ? <Radio className="h-4 w-4 text-[#7bd0ff]" /> : <Compass className="h-4 w-4 text-[#f59e0b]" />}
          <span>{mode === 'morse'
            ? (isEn ? 'Morse Receiver (RX) — Mic & Optical Flash' : 'Mors Alıcısı (RX) — Mikrofon & Kamera Flaş Çözücü')
            : (isEn ? 'Zero-GPS Celestial Sun & Polaris Compass' : 'GPS-siz Güneş & Kutup Yıldızı Gök Pusulası')}</span>
        </div>
        <div className="flex gap-1.5 text-xs font-semibold">
          <button
            onClick={() => setMode('morse')}
            className={`rounded border px-2.5 py-1 ${mode === 'morse' ? 'border-[#7bd0ff] bg-[#7bd0ff] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Radio className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Morse RX' : 'Mors RX'}
          </button>
          <button
            onClick={() => setMode('celestial')}
            className={`rounded border px-2.5 py-1 ${mode === 'celestial' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Compass className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Sun / Star Compass' : 'Gök Pusulası'}
          </button>
        </div>
      </div>

      {mode === 'morse' ? (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <button
              onClick={() => setRxMethod('mic')}
              className={`rounded border px-2.5 py-1.5 font-semibold ${rxMethod === 'mic' ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}
            >
              <Mic className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Audio Mic' : 'Ses Mikrofonu'}
            </button>
            <button
              onClick={() => setRxMethod('cam')}
              className={`rounded border px-2.5 py-1.5 font-semibold ${rxMethod === 'cam' ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#fcd34d]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}
            >
              <Camera className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Flashlight Camera' : 'Flaş / Kamera Işık'}
            </button>
            <button
              onClick={() => setRxMethod('file')}
              className={`rounded border px-2.5 py-1.5 font-semibold ${rxMethod === 'file' ? 'border-[#10b981] bg-[#10b981]/20 text-[#6ee7b7]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}
            >
              <FileAudio className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'WAV / 700Hz Self-Test' : 'WAV / 700Hz Oto-Test'}
            </button>

            <div className="ml-auto flex flex-wrap items-center gap-2">
              <label className="text-[11px] text-[#94a3b8]">
                {isEn ? 'Tone:' : 'Ton:'}
                <select
                  value={targetToneHz}
                  onChange={(e) => setTargetToneHz(Number(e.target.value))}
                  className="ml-1 rounded border border-[#334155] bg-[#0b1120] px-1.5 py-1 text-xs text-[#f8fafc]"
                >
                  <option value={0}>{isEn ? 'Auto Scan' : 'Oto Tara'}</option>
                  <option value={600}>600 Hz</option>
                  <option value={700}>700 Hz (CW Std)</option>
                  <option value={740}>740 Hz (TX Beacon)</option>
                  <option value={800}>800 Hz</option>
                  <option value={1000}>1000 Hz</option>
                </select>
              </label>
              <label className="text-[11px] text-[#94a3b8]">
                Dit (ms):
                <input
                  type="number"
                  min={40}
                  max={250}
                  value={ditUnitMs}
                  onChange={(e) => setDitUnitMs(Number(e.target.value) || 85)}
                  className="ml-1 w-14 rounded border border-[#334155] bg-[#0b1120] px-1.5 py-1 text-xs font-mono text-[#f8fafc]"
                />
              </label>
            </div>
          </div>

          {rxMethod === 'mic' && (
            <div className="flex flex-wrap items-center gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs">
              <button
                onClick={() => (listening ? stopRx() : startMicRx())}
                className={`rounded px-3 py-1.5 font-bold ${listening ? 'bg-[#dc2626] text-white' : 'bg-[#0284c7] text-white'}`}
              >
                {listening ? <><MicOff className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Stop Mic RX' : 'Mikrofonu Durdur'}</> : <><Mic className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Start Mic Morse RX' : 'Mikrofondan Mors Çöz'}</>}
              </button>
              <div className="flex-1 min-w-[140px]">
                <div className="flex justify-between text-[10px] text-[#94a3b8] mb-1">
                  <span>{rxActive ? (isEn ? 'TONE DETECTED' : 'SİNYAL ALGILANDI') : (isEn ? 'Listening / Idle' : 'Dinleniyor / Bekleme')}</span>
                  <span className="font-mono">{signalLevel}%</span>
                </div>
                <div className="h-2 w-full rounded bg-[#1e293b] overflow-hidden">
                  <div className={`h-full transition-all duration-75 ${rxActive ? 'bg-[#10b981]' : 'bg-[#38bdf8]'}`} style={{ width: `${signalLevel}%` }} />
                </div>
              </div>
            </div>
          )}

          {rxMethod === 'cam' && (
            <div className="flex flex-wrap items-center gap-3 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs">
              <button
                onClick={() => (camActive ? stopRx() : startCamRx())}
                className={`rounded px-3 py-1.5 font-bold ${camActive ? 'bg-[#dc2626] text-white' : 'bg-[#d97706] text-[#0b1120]'}`}
              >
                <Eye className="inline h-3.5 w-3.5 mr-1" />{camActive ? (isEn ? 'Stop Camera' : 'Kamerayı Kapat') : (isEn ? 'Start Flash Optical RX' : 'Flaş / Fener Mors Çöz')}
              </button>
              <video ref={videoRef} muted playsInline className="h-14 w-20 rounded border border-[#334155] bg-black object-cover" />
              <canvas ref={canvasRef} width={64} height={64} className="hidden" />
              <div className="flex-1 text-[11px] text-[#94a3b8]">
                {isEn
                  ? 'Point center frame toward a distant flashlight or blinker beacon; brightness spikes decode automatically.'
                  : 'Uzak fener veya flaş ışığını kamera merkezine tutun; parlaklık darbeleri otomatik nokta/çizgi çözülür.'}
              </div>
            </div>
          )}

          {rxMethod === 'file' && (
            <div className="flex flex-wrap items-center gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs">
              <button
                onClick={() => runSelfTest700HzSos(true)}
                className="rounded bg-[#10b981] px-3 py-1.5 font-bold text-[#0b1120]"
              >
                <Play className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Synth & Decode 700Hz SOS' : '700Hz SOS Üret & Çöz'}
              </button>
              <button
                onClick={() => runSelfTest700HzSos(false)}
                className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-semibold text-[#cbd5e1]"
              >
                <Volume2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Silent Backend Self-Test' : 'Sessiz Goertzel Testi'}
              </button>
              <label className="cursor-pointer rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-semibold text-[#7bd0ff]">
                {isEn ? 'Decode .WAV File' : '.WAV Dosyası Çöz'}
                <input type="file" accept=".wav,audio/wav" className="hidden" onChange={(e) => handleWavFileUpload(e.target.files?.[0] || null)} />
              </label>
            </div>
          )}

          {/* Manual dot/dash keyer & output */}
          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <span className="text-[11px] text-[#94a3b8] mr-1">{isEn ? 'Visual/Manual Tap:' : 'Gözle Giriş:'}</span>
            <button onClick={() => pushMorseSymbol('.')} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 font-mono font-bold text-[#7bd0ff]">•</button>
            <button onClick={() => pushMorseSymbol('-')} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 font-mono font-bold text-[#f59e0b]">—</button>
            <button onClick={() => pushMorseSymbol(' ')} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[11px] text-[#cbd5e1]">{isEn ? 'Char Gap' : 'Harf Boşluğu'}</button>
            <button onClick={() => pushMorseSymbol(' / ')} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[11px] text-[#cbd5e1]">/ {isEn ? 'Word' : 'Kelime'}</button>
            <button onClick={() => { setMorseSymbols(''); setBackendResult(null); }} className="ml-auto rounded border border-[#334155] px-2 py-1 text-[11px] text-[#f87171]">
              <RotateCcw className="inline h-3 w-3 mr-1" />{isEn ? 'Clear' : 'Temizle'}
            </button>
          </div>

          <div className="grid gap-2 sm:grid-cols-2">
            <div className="rounded border border-[#1e293b] bg-[#050811] p-2.5">
              <div className="text-[10px] font-bold uppercase text-[#64748b] mb-1">{isEn ? 'Detected Morse Buffer' : 'Çözülen Mors Dizisi'}</div>
              <input
                value={morseSymbols}
                onChange={(e) => setMorseSymbols(e.target.value)}
                placeholder="... --- ..."
                className="w-full bg-transparent font-mono text-sm tracking-widest text-[#7bd0ff] focus:outline-none"
              />
            </div>
            <div className="rounded border border-[#10b981]/40 bg-[#050811] p-2.5">
              <div className="text-[10px] font-bold uppercase text-[#10b981] mb-1">{isEn ? 'Decoded Message' : 'Çözülen Metin'}</div>
              <div className="font-mono text-base font-extrabold tracking-wider text-[#f8fafc] break-all">
                {decodedTextLive || (backendResult?.text || '—')}
              </div>
              {backendResult && (
                <div className="mt-1 text-[10px] font-mono text-[#6ee7b7]">
                  Goertzel {backendResult.detected_freq_hz} Hz · {backendResult.estimated_wpm} WPM · {Math.round(backendResult.confidence * 100)}%
                </div>
              )}
            </div>
          </div>
          {rxError && <div className="text-xs text-[#fca5a5]">{rxError}</div>}
        </div>
      ) : (
        <div className="space-y-3">
          {/* Quick location + UTC clock */}
          <div className="flex flex-wrap gap-1">
            {CITY_PRESETS.map((c) => (
              <button
                key={c.name}
                onClick={() => { setLat(c.lat); setLon(c.lon); }}
                className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[11px] text-[#cbd5e1] hover:border-[#f59e0b]"
              >
                {c.name}
              </button>
            ))}
          </div>

          <div className="grid gap-2 sm:grid-cols-4 text-xs">
            <label className="text-[#94a3b8]">
              {isEn ? 'Lat (°N)' : 'Enlem (°K)'}
              <input type="number" step="0.01" value={lat} onChange={(e) => setLat(Number(e.target.value) || 0)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
            </label>
            <label className="text-[#94a3b8]">
              {isEn ? 'Lon (°E)' : 'Boylam (°D)'}
              <input type="number" step="0.01" value={lon} onChange={(e) => setLon(Number(e.target.value) || 0)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
            </label>
            <div className="sm:col-span-2 text-[#94a3b8]">
              <div className="flex items-center justify-between">
                <span>UTC {isEn ? 'Clock' : 'Saati'}</span>
                <label className="flex items-center gap-1 text-[10px] cursor-pointer text-[#7bd0ff]">
                  <input type="checkbox" checked={useSystemNow} onChange={(e) => setUseSystemNow(e.target.checked)} />
                  {isEn ? 'Live Clock' : 'Canlı Saat'}
                </label>
              </div>
              <input
                type="datetime-local"
                disabled={useSystemNow}
                value={useSystemNow ? new Date(effectiveTsSec * 1000).toISOString().slice(0, 16) : manualUtcIso}
                onChange={(e) => setManualUtcIso(e.target.value)}
                className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc] disabled:opacity-60"
              />
            </div>
          </div>

          <div className="grid gap-3 md:grid-cols-12 items-center">
            {/* Interactive Solar & Shadow Compass SVG */}
            <div className="md:col-span-5 flex flex-col items-center rounded border border-[#1e293b] bg-[#050811] p-2.5">
              <svg viewBox="0 0 200 200" className="h-44 w-44">
                <circle cx="100" cy="100" r="82" fill="#0b1120" stroke="#334155" strokeWidth="2" />
                <circle cx="100" cy="100" r="52" fill="none" stroke="#1e293b" strokeDasharray="3 3" />
                <text x="100" y="13" textAnchor="middle" fill="#f87171" fontSize="11" fontWeight="bold">K / N</text>
                <text x="188" y="104" textAnchor="middle" fill="#94a3b8" fontSize="10">D</text>
                <text x="100" y="194" textAnchor="middle" fill="#94a3b8" fontSize="10">G</text>
                <text x="12" y="104" textAnchor="middle" fill="#94a3b8" fontSize="10">B</text>
                {/* Sun Azimuth */}
                <line x1="100" y1="100" x2={sunPt.x} y2={sunPt.y} stroke="#f59e0b" strokeWidth="2.5" />
                <circle cx={sunPt.x} cy={sunPt.y} r="6" fill="#f59e0b" />
                {/* Shadow True Azimuth */}
                <line x1="100" y1="100" x2={shadPt.x} y2={shadPt.y} stroke="#38bdf8" strokeWidth="2" strokeDasharray="4 2" />
                <circle cx={shadPt.x} cy={shadPt.y} r="4" fill="#38bdf8" />
                {/* Operator Facing True Heading */}
                <line x1="100" y1="100" x2={facePt.x} y2={facePt.y} stroke="#10b981" strokeWidth="3" />
                <circle cx="100" cy="100" r="4" fill="#f8fafc" />
              </svg>
              <div className="flex flex-wrap justify-center gap-2 text-[10px]">
                <span className="text-[#f59e0b]">● {isEn ? 'Sun' : 'Güneş'} {sunAz.toFixed(1)}°</span>
                <span className="text-[#38bdf8]">● {isEn ? 'Shadow' : 'Gölge'} {shadowAz.toFixed(1)}°</span>
                <span className="text-[#10b981]">● {isEn ? 'Facing' : 'Bakışın'} {facingTrueDeg.toFixed(1)}°</span>
              </div>
            </div>

            {/* Readings & Field Shadow Stick + Polaris Helpers */}
            <div className="md:col-span-7 space-y-2 text-xs">
              <div className="grid grid-cols-2 gap-2">
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[10px] text-[#94a3b8]"><Sun className="inline h-3 w-3 text-[#f59e0b] mr-1" />{isEn ? 'Sun Azimuth / El' : 'Güneş Azimutu / Yüks.'}</div>
                  <div className="font-mono font-bold text-[#f8fafc]">{sunAz.toFixed(1)}° ({celestial?.sun_cardinal || ''}) · {sunEl.toFixed(1)}°</div>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Stick Shadow Direction' : 'Çubuk Gölge Yönü (Gerçek)'}</div>
                  <div className="font-mono font-bold text-[#7bd0ff]">
                    {shadowAz.toFixed(1)}° {celestial?.shadow_cardinal || ''}
                    {celestial?.shadow_length_per_1m_stick != null && ` (${celestial.shadow_length_per_1m_stick}m/1m)`}
                  </div>
                </div>
              </div>

              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2 space-y-1">
                <div className="flex justify-between">
                  <span className="text-[#cbd5e1]">{isEn ? 'Measured shadow angle vs your forward gaze:' : 'Baktığın yöne göre gölgenin açısı:'}</span>
                  <span className="font-mono font-bold text-[#10b981]">{shadowRelDeg}° → {facingTrueDeg.toFixed(0)}° ({celestial?.derived_facing_cardinal || ''})</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={355}
                  step={5}
                  value={shadowRelDeg}
                  onChange={(e) => setShadowRelDeg(Number(e.target.value))}
                  className="w-full accent-[#10b981]"
                />
                <div className="text-[10px] text-[#94a3b8]">
                  {isEn
                    ? 'Place a vertical stick on flat ground. Note which clock angle the shadow falls relative to your chest (0°=straight ahead, 90°=right). True heading updates live.'
                    : 'Düz zemine dik bir çubuk dikin. Gölgenin vücudunuza göre açısını (0°=tam önünüz, 90°=sağınız) seçin; gerçek yönünüz anında hesaplanır.'}
                </div>
              </div>

              {/* Night Polaris Clinometer */}
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2 space-y-1">
                <div className="flex justify-between items-center">
                  <span className="text-[#cbd5e1]"><Moon className="inline h-3 w-3 text-[#7bd0ff] mr-1" />{isEn ? 'Night Polaris Elevation (Horizon→Star):' : 'Gece Kutup Yıldızı Yüksekliği:'}</span>
                  <span className="font-mono font-bold text-[#7bd0ff]">{polarisElDeg.toFixed(1)}° ≈ {polarisElDeg.toFixed(1)}° K {isEn ? 'Lat' : 'Enlem'}</span>
                </div>
                <input
                  type="range"
                  min={20}
                  max={65}
                  step={0.5}
                  value={polarisElDeg}
                  onChange={(e) => setPolarisElDeg(Number(e.target.value))}
                  className="w-full accent-[#38bdf8]"
                />
                <div className="text-[10px] text-[#94a3b8]">
                  {isEn
                    ? 'Locate Big Dipper (Ursa Major) outer cup stars (Dubhe→Merak) and extend 5× upward to find Polaris = 0° True North. Horizon altitude ≈ Latitude.'
                    : 'Büyük Ayı (Kepçe) ucundaki iki yıldızı (Merak→Dubhe) 5 kat yukarı uzatın = Kutup Yıldızı (0° Gerçek Kuzey). Ufuk açısı ≈ Enleminizdir.'}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

