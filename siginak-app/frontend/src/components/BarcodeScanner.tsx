import { useEffect, useRef, useState } from 'react';
import { AlertTriangle, Camera, CheckCircle2, QrCode, ScanBarcode, Upload, XCircle } from 'lucide-react';
import { prepareZXingModule, readBarcodes, type ReaderOptions } from '../vendor/zxing-wasm/reader/index.js';
import { parseGs1Barcode, type ParsedBarcode } from '../utils/gs1Parser';

interface BarcodeScannerProps {
  isEn: boolean;
  onDecoded: (parsed: ParsedBarcode) => void;
}

const SCAN_READER_OPTIONS: ReaderOptions = {
  formats: ['DataMatrix', 'EAN-13', 'EAN-8', 'UPC-A', 'UPC-E', 'Code128', 'QRCode'],
  tryHarder: true,
  tryRotate: true,
  tryInvert: true,
  maxNumberOfSymbols: 3,
};

let zxingReadyPromise: Promise<unknown> | null = null;

function ensureLocalZxingWasm(): Promise<unknown> {
  if (!zxingReadyPromise) {
    zxingReadyPromise = Promise.resolve(
      prepareZXingModule({
        overrides: {
          locateFile: (path: string) => `/wasm/${path.replace(/^.*\//, '')}`,
        },
        fireImmediately: true,
      }),
    ).catch((err) => {
      zxingReadyPromise = null;
      throw err;
    });
  }
  return zxingReadyPromise;
}

export function BarcodeScanner({ isEn, onDecoded }: BarcodeScannerProps) {
  const [camActive, setCamActive] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [manualInput, setManualInput] = useState('');
  const [lastParsed, setLastParsed] = useState<ParsedBarcode | null>(null);
  const [wasmReady, setWasmReady] = useState(false);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const timerRef = useRef<number | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const stopCamera = () => {
    if (timerRef.current !== null) {
      window.clearInterval(timerRef.current);
      timerRef.current = null;
    }
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((t) => t.stop());
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
    setCamActive(false);
  };

  useEffect(() => {
    ensureLocalZxingWasm()
      .then(() => setWasmReady(true))
      .catch((e) => setErr(String(e?.message || e)));
    return () => stopCamera();
  }, []);

  const handleDecodedRaw = (rawText: string, format: string) => {
    const parsed = parseGs1Barcode(rawText, format);
    setLastParsed(parsed);
    setErr('');
    onDecoded(parsed);
  };

  const startCamera = async () => {
    setErr('');
    if (!navigator.mediaDevices?.getUserMedia) {
      setErr(
        isEn
          ? 'Camera API is unavailable here (use HTTPS/localhost or upload a photo below).'
          : 'Bu ortamda kamera erişimi kapalı (HTTPS/localhost kullanın veya aşağıdan fotoğraf yükleyin).',
      );
      return;
    }
    try {
      await ensureLocalZxingWasm();
      setWasmReady(true);
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: { ideal: 'environment' }, width: { ideal: 1280 }, height: { ideal: 720 } },
        audio: false,
      });
      streamRef.current = stream;
      setCamActive(true);
      window.setTimeout(() => {
        if (videoRef.current) {
          videoRef.current.srcObject = stream;
          videoRef.current.play().catch(() => {});
        }
      }, 60);

      const canvas = document.createElement('canvas');
      let scanning = false;
      timerRef.current = window.setInterval(async () => {
        if (scanning || !videoRef.current || videoRef.current.readyState < 2) return;
        const vw = videoRef.current.videoWidth;
        const vh = videoRef.current.videoHeight;
        if (!vw || !vh) return;
        scanning = true;
        try {
          canvas.width = vw;
          canvas.height = vh;
          const ctx = canvas.getContext('2d', { willReadFrequently: true });
          if (ctx) {
            ctx.drawImage(videoRef.current, 0, 0, vw, vh);
            const imgData = ctx.getImageData(0, 0, vw, vh);
            const results = await readBarcodes(imgData, SCAN_READER_OPTIONS);
            const valid = results.find((r) => r.isValid && r.text);
            if (valid) {
              handleDecodedRaw(valid.text, valid.format);
              stopCamera();
            }
          }
        } catch {
          // Transient frame error ignored during continuous scan
        } finally {
          scanning = false;
        }
      }, 260);
    } catch (e: any) {
      stopCamera();
      setErr(
        isEn
          ? `Camera start failed: ${e?.message || e}`
          : `Kamera başlatılamadı: ${e?.message || e}`,
      );
    }
  };

  const decodeFile = async (file: File) => {
    setBusy(true);
    setErr('');
    try {
      await ensureLocalZxingWasm();
      setWasmReady(true);
      const results = await readBarcodes(file, SCAN_READER_OPTIONS);
      const valid = results.find((r) => r.isValid && r.text) || results.find((r) => Boolean(r.text));
      if (!valid || !valid.text) {
        setErr(
          isEn
            ? 'No readable EAN-13 / DataMatrix / QR code detected in this image. Ensure sharp focus and good contrast.'
            : 'Bu görselde okunabilir barkod (EAN-13 / İTS DataMatrix / QR) tespit edilemedi. Daha net ve kontrastlı fotoğraf deneyin.',
        );
      } else {
        handleDecodedRaw(valid.text, valid.format);
      }
    } catch (e: any) {
      setErr(isEn ? `Barcode WASM decode error: ${e?.message || e}` : `Barkod çözme hatası: ${e?.message || e}`);
    } finally {
      setBusy(false);
    }
  };

  const submitManual = () => {
    const val = manualInput.trim();
    if (!val) return;
    handleDecodedRaw(val, val.startsWith('01') || val.includes('(01)') ? 'DataMatrix (GS1 İTS)' : 'Manual');
  };

  return (
    <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ScanBarcode className="h-4 w-4 text-[#38bdf8]" />
          <span className="text-sm font-bold text-[#f8fafc]">
            {isEn ? 'Offline Barcode & Turkey İTS 2D Karekod Decoder (zxing-wasm)' : 'Çevrimdışı Barkod & Türkiye İTS 2D Karekod Çözücü'}
          </span>
        </div>
        <span
          className={`rounded-full border px-2 py-0.5 font-mono text-[10px] ${
            wasmReady
              ? 'border-[#10b981]/50 bg-[#10b981]/10 text-[#56e5a9]'
              : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'
          }`}
        >
          {wasmReady ? 'WASM /wasm/ READY • 0 CDN' : 'WASM loading...'}
        </span>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        {!camActive ? (
          <button
            type="button"
            onClick={startCamera}
            className="inline-flex items-center gap-1.5 rounded bg-[#38bdf8] px-3 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#7dd3fc]"
          >
            <Camera className="h-3.5 w-3.5" />
            {isEn ? 'Live Camera Scan' : 'Kameradan Tara'}
          </button>
        ) : (
          <button
            type="button"
            onClick={stopCamera}
            className="inline-flex items-center gap-1.5 rounded bg-[#ef4444] px-3 py-1.5 text-xs font-bold text-white"
          >
            <XCircle className="h-3.5 w-3.5" />
            {isEn ? 'Stop Camera' : 'Kamerayı Durdur'}
          </button>
        )}

        <input
          ref={fileRef}
          type="file"
          accept="image/*"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) decodeFile(f);
            e.target.value = '';
          }}
        />
        <button
          type="button"
          disabled={busy}
          onClick={() => fileRef.current?.click()}
          className="inline-flex items-center gap-1.5 rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#e2e8f0] hover:border-[#38bdf8] disabled:opacity-50"
        >
          <Upload className="h-3.5 w-3.5 text-[#38bdf8]" />
          {busy
            ? isEn ? 'Decoding...' : 'Çözülüyor...'
            : isEn ? 'Upload Box Barcode Photo' : 'Kutu Barkod Fotoğrafı Yükle'}
        </button>

        <div className="flex flex-1 min-w-[220px] gap-1.5">
          <input
            value={manualInput}
            onChange={(e) => setManualInput(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && submitManual()}
            placeholder={isEn ? 'EAN-13 / GTIN or USB scanner GS1 string...' : 'EAN-13 (8699...) veya İTS Karekod / USB barkod...'}
            className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-xs text-[#f8fafc] focus:border-[#38bdf8] focus:outline-none"
          />
          <button
            type="button"
            onClick={submitManual}
            className="inline-flex items-center gap-1 rounded border border-[#f59e0b]/50 bg-[#f59e0b]/15 px-3 py-1.5 text-xs font-bold text-[#ffc174] hover:bg-[#f59e0b]/25"
          >
            <QrCode className="h-3.5 w-3.5" />
            {isEn ? 'Parse' : 'Çözümle'}
          </button>
        </div>
      </div>

      {camActive && (
        <div className="relative overflow-hidden rounded border border-[#38bdf8]/50 bg-black max-w-md">
          <video ref={videoRef} playsInline muted className="w-full max-h-64 object-contain" />
          <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-black/70 px-2 py-1 text-center font-mono text-[11px] text-[#38bdf8]">
            {isEn ? 'Align EAN-13 barcode or DataMatrix square inside frame...' : 'EAN-13 barkodu veya İTS 2D karekodu çerçeveye yaklaştırın...'}
          </div>
        </div>
      )}

      {err && (
        <div className="rounded border border-[#ef4444]/40 bg-[#ef4444]/10 p-2.5 text-xs text-[#fca5a5]">
          {err}
        </div>
      )}

      {lastParsed && (
        <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 font-bold text-[#38bdf8]">
              <CheckCircle2 className="h-4 w-4 text-[#10b981]" />
              {isEn ? 'Decoded Format:' : 'Çözülen Biçim:'} <span className="font-mono">{lastParsed.format}</span>
            </span>
            {lastParsed.expiryStatus === 'expired' && (
              <span className="inline-flex items-center gap-1 rounded bg-[#ef4444] px-2 py-0.5 font-bold text-white">
                <AlertTriangle className="h-3.5 w-3.5" />
                {isEn ? 'EXPIRED MEDICATION — DO NOT USE' : 'SON KULLANMA TARİHİ GEÇMİŞ!'}
              </span>
            )}
            {lastParsed.expiryStatus === 'expiring_soon' && (
              <span className="rounded bg-[#f59e0b]/20 border border-[#f59e0b]/50 px-2 py-0.5 font-bold text-[#ffc174]">
                {isEn ? `Expiring in ${lastParsed.daysUntilExpiry}d` : `SKT Yaklaşıyor (${lastParsed.daysUntilExpiry} gün)`}
              </span>
            )}
            {lastParsed.expiryStatus === 'ok' && (
              <span className="rounded bg-[#10b981]/15 border border-[#10b981]/40 px-2 py-0.5 font-bold text-[#56e5a9]">
                {isEn ? 'Valid SKT' : 'SKT Geçerli'}
              </span>
            )}
          </div>

          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 font-mono">
            <div className="rounded border border-[#1e293b] bg-[#111827] p-2">
              <div className="text-[10px] text-[#94a3b8]">GTIN-14 (01)</div>
              <div className="font-bold text-[#f8fafc] break-all">{lastParsed.gtin14 || '—'}</div>
            </div>
            <div className="rounded border border-[#1e293b] bg-[#111827] p-2">
              <div className="text-[10px] text-[#94a3b8]">EAN-13 / Barkod</div>
              <div className="font-bold text-[#f8fafc] break-all">{lastParsed.ean13 || '—'}</div>
            </div>
            <div className="rounded border border-[#1e293b] bg-[#111827] p-2">
              <div className="text-[10px] text-[#94a3b8]">SKT / EXP (17)</div>
              <div className={`font-bold ${lastParsed.expiryStatus === 'expired' ? 'text-[#f87171]' : 'text-[#56e5a9]'}`}>
                {lastParsed.expiryIso || '—'}
              </div>
            </div>
            <div className="rounded border border-[#1e293b] bg-[#111827] p-2">
              <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Lot (10) / Serial (21)' : 'Parti (10) / Seri (21)'}</div>
              <div className="font-bold text-[#f8fafc] break-all">
                {[lastParsed.lot, lastParsed.serial].filter(Boolean).join(' / ') || '—'}
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

