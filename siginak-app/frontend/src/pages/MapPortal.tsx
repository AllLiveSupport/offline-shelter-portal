import { useEffect, useRef, useState } from 'react';
import { BookOpen, Compass, Download, Globe, Maximize2, Minimize2, X } from 'lucide-react';
import { useLang } from '../i18n';
import { useTheme } from '../theme';
import { MorseAndCelestialPanel } from '../components/MorseAndCelestialPanel';
import { MapFieldJournalPanel } from '../components/MapFieldJournalPanel';

export interface MapPinFocus {
  lat: number;
  lon: number;
  note: string;
  nonce: number;
}

interface PmStatus {
  world?: boolean;
  emea?: boolean;
  geonames?: boolean;
  vector?: boolean;
  satellite?: boolean;
  routes?: boolean;
}

export function MapPortal({
  visible = true,
  usbRoot = '',
  hasWhisper = false,
  focusPin = null,
  onOpenWorldCatalog,
}: {
  visible?: boolean;
  usbRoot?: string;
  hasWhisper?: boolean;
  focusPin?: MapPinFocus | null;
  onOpenWorldCatalog?: () => void;
}) {
  const { lang } = useLang();
  const { theme } = useTheme();
  const isEn = lang === 'en';
  const [fs, setFs] = useState(false);
  const [showCompass, setShowCompass] = useState(false);
  const [showJournalDrawer, setShowJournalDrawer] = useState(false);
  const [mapEpoch, setMapEpoch] = useState(0);
  const [iframeReady, setIframeReady] = useState(false);
  const [pmStatus, setPmStatus] = useState<PmStatus | null>(null);
  const [worldPillDismissed, setWorldPillDismissed] = useState(false);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const prevUsbRootRef = useRef(usbRoot);
  const pendingFocusRef = useRef<MapPinFocus | null>(null);
  const initialThemeRef = useRef(theme);

  useEffect(() => {
    if (!iframeReady) return;
    try {
      iframeRef.current?.contentWindow?.postMessage({ type: 'siginak_theme', theme }, '*');
    } catch {}
  }, [theme, iframeReady]);

  useEffect(() => {
    if (!visible) return;
    fetch('/pm/status.json', { cache: 'no-store' })
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => { if (j && typeof j === 'object') setPmStatus(j); })
      .catch(() => {});
  }, [visible, usbRoot, mapEpoch]);

  useEffect(() => {
    const onK = (e: KeyboardEvent) => { if (e.key === 'Escape') setFs(false); };
    window.addEventListener('keydown', onK);
    return () => window.removeEventListener('keydown', onK);
  }, []);

  // Only force a full iframe remount when usbRoot actually changes
  useEffect(() => {
    if (prevUsbRootRef.current !== usbRoot) {
      prevUsbRootRef.current = usbRoot;
      setIframeReady(false);
      setMapEpoch((n) => n + 1);
    }
  }, [usbRoot]);

  // Preserve zoom & viewport position on normal Refresh via postMessage
  useEffect(() => {
    const refreshMap = () => {
      try {
        const win = iframeRef.current?.contentWindow;
        if (win && iframeReady) {
          win.postMessage({ type: 'siginak_map_refresh' }, '*');
          return;
        }
      } catch {}
      setMapEpoch((n) => n + 1);
    };
    window.addEventListener('siginak-refresh', refreshMap);
    return () => window.removeEventListener('siginak-refresh', refreshMap);
  }, [iframeReady]);

  // Sync map custom pins <-> /api/disk-state & forward siginak_send_pin to /api/lan-chat WebSocket
  useEffect(() => {
    const onMsg = (ev: MessageEvent) => {
      if (ev.source !== iframeRef.current?.contentWindow) return;
      if (ev.data?.type === 'siginak_pins_updated' && Array.isArray(ev.data.pins)) {
        fetch('/api/disk-state', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ create_marker: false, custom_pins: ev.data.pins }),
        }).catch(() => {});
      } else if (ev.data?.type === 'siginak_send_pin' && typeof ev.data.lat === 'number' && typeof ev.data.lon === 'number') {
        const la = Number(ev.data.lat);
        const lo = Number(ev.data.lon);
        const note = String(ev.data.note || 'Pin');
        const proto = location.protocol === 'https:' ? 'wss' : 'ws';
        try {
          const ws = new WebSocket(`${proto}://${location.host}/api/lan-chat`);
          ws.onopen = () => {
            ws.send(JSON.stringify({
              id: Date.now(),
              sender: isEn ? 'Map Operator' : 'Harita Operatörü',
              text: note,
              kind: 'pin',
              lat: la,
              lon: lo,
              ts: new Date().toLocaleTimeString(isEn ? 'en-US' : 'tr-TR', { hour: '2-digit', minute: '2-digit' }),
            }));
            setTimeout(() => { try { ws.close(); } catch {} }, 250);
          };
        } catch {}
      }
    };
    window.addEventListener('message', onMsg);
    return () => window.removeEventListener('message', onMsg);
  }, [isEn]);

  const pushSavedPinsToIframe = async () => {
    try {
      const [dr, jr] = await Promise.all([
        fetch('/api/disk-state').catch(() => null),
        fetch('/api/field/map-journal').catch(() => null),
      ]);
      const dj = dr && dr.ok ? await dr.json() : null;
      const jj = jr && jr.ok ? await jr.json() : null;
      const basePins = Array.isArray(dj?.custom_pins) ? dj.custom_pins : [];
      const journalPins = Array.isArray(jj?.entries)
        ? jj.entries
            .filter((e: any) => typeof e.lat === 'number' && typeof e.lon === 'number')
            .map((e: any) => ({
              lat: e.lat,
              lon: e.lon,
              note: `[${e.category || 'saha'}] ${e.title || e.note || 'Saha Kaydı'}`,
            }))
        : [];
      const merged = [...basePins];
      for (const jp of journalPins) {
        if (!merged.some((p: any) => Math.abs(p.lat - jp.lat) < 1e-5 && Math.abs(p.lon - jp.lon) < 1e-5)) {
          merged.push(jp);
        }
      }
      if (merged.length) {
        iframeRef.current?.contentWindow?.postMessage({ type: 'siginak_sync_pins', pins: merged }, '*');
      }
    } catch {}
  };

  useEffect(() => {
    if (!focusPin) return;
    pendingFocusRef.current = focusPin;
    if (iframeReady && iframeRef.current?.contentWindow) {
      iframeRef.current.contentWindow.postMessage(
        { type: 'siginak_focus_pin', lat: focusPin.lat, lon: focusPin.lon, note: focusPin.note },
        '*',
      );
      pendingFocusRef.current = null;
    }
  }, [focusPin, iframeReady]);

  useEffect(() => {
    if (!visible) return;
    const t = setTimeout(() => {
      try {
        iframeRef.current?.contentWindow?.dispatchEvent(new Event('resize'));
      } catch {}
    }, 60);
    return () => clearTimeout(t);
  }, [visible, fs]);

  return (
    <div className={fs ? 'fixed inset-0 z-50 bg-[#0b1120] p-2 flex flex-col' : 'relative h-[calc(100vh-118px)] min-h-[640px] w-full overflow-hidden rounded-lg border border-[#334155] bg-[#0b1120]'}>
      {pmStatus && (!pmStatus.vector || !pmStatus.satellite || !pmStatus.routes || !pmStatus.world || !pmStatus.emea) && !worldPillDismissed && (
        <div className="absolute left-3 bottom-3 z-20 flex flex-wrap items-center gap-2 rounded-lg border border-[#38bdf8]/45 bg-[#0b1120]/95 px-3 py-1.5 text-[11px] shadow-xl backdrop-blur-xs">
          <Globe className="h-3.5 w-3.5 text-[#38bdf8] shrink-0" />
          <span className="text-[#e2e8f0]">
            {isEn
              ? `TR: ${pmStatus.vector ? 'Vector ✓' : 'Vector missing'} · ${pmStatus.satellite ? 'Sat ✓' : 'Sat missing'} · ${pmStatus.routes ? 'Route ✓' : 'Route missing'} | World: ${pmStatus.world ? 'Cities ✓' : 'Cities missing'} · ${pmStatus.emea ? 'EMEA ✓' : 'EMEA missing'}`
              : `TR: ${pmStatus.vector ? 'Vektör ✓' : 'Vektör yok'} · ${pmStatus.satellite ? 'Uydu ✓' : 'Uydu yok'} · ${pmStatus.routes ? 'Rota ✓' : 'Rota yok'} | Dünya: ${pmStatus.world ? 'Şehirler ✓' : 'Şehirler yok'} · ${pmStatus.emea ? 'EMEA ✓' : 'EMEA yok'}`}
          </span>
          {onOpenWorldCatalog && (
            <button
              onClick={onOpenWorldCatalog}
              className="rounded bg-[#f59e0b] px-2 py-0.5 text-[10px] font-bold text-[#0b1120] hover:bg-[#fbbf24]"
            >
              <Download className="inline h-3 w-3 mr-1" />
              {(!pmStatus.vector || !pmStatus.satellite || !pmStatus.routes)
                ? (isEn ? 'Install TR & World Maps' : 'TR & Dünya Haritasını Kur')
                : (isEn ? 'Install World Map' : 'Dünya Haritasını Kur')}
            </button>
          )}
          <button
            onClick={() => setWorldPillDismissed(true)}
            className="text-[#94a3b8] hover:text-white"
            aria-label="Dismiss"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
      <div className="absolute right-3 bottom-3 z-20 flex items-center gap-2">
        <button
          onClick={() => { setShowJournalDrawer((v) => !v); setShowCompass(false); }}
          className={`rounded border px-2.5 py-1.5 text-xs font-semibold shadow-lg ${showJournalDrawer ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]/90 text-[#7bd0ff] hover:border-[#38bdf8]'}`}
          title={isEn ? 'Attach Voice, Photo, Sketch & Export GPX/KML/CoT' : 'Haritaya Ses, Fotoğraf, Kroki Ekle & GPX/KML/ATAK CoT İndir'}
        >
          <BookOpen className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Field Journal' : 'Saha Günlüğü / Kroki'}
        </button>
        <button
          onClick={() => { setShowCompass((v) => !v); setShowJournalDrawer(false); }}
          className={`rounded border px-2.5 py-1.5 text-xs font-semibold shadow-lg ${showCompass ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]/90 text-[#f8fafc] hover:border-[#f59e0b]'}`}
          title={isEn ? 'Sun/Shadow & Polaris Celestial Compass (Zero-GPS Backup)' : 'GPS-siz Güneş & Kutup Yıldızı Gök Pusulası'}
        >
          <Compass className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Celestial Compass' : 'Gök Pusulası'}
        </button>
        <button
          onClick={() => setFs((v) => !v)}
          className="rounded border border-[#334155] bg-[#0b1120]/90 px-2.5 py-1.5 text-xs font-semibold text-[#f8fafc] shadow-lg hover:border-[#f59e0b]"
          title={fs ? (isEn ? 'Exit fullscreen (ESC)' : 'Tam ekrandan çık (ESC)') : (isEn ? 'Fullscreen map' : 'Tam ekran harita')}
        >
          {fs ? <><Minimize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Exit Fullscreen' : 'Tam Ekrandan Çık'}</> : <><Maximize2 className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Fullscreen' : 'Tam Ekran'}</>}
        </button>
      </div>
      {showJournalDrawer && (
        <div className="absolute right-3 bottom-14 z-20 w-[94vw] max-w-[780px] max-h-[78vh] overflow-y-auto rounded-lg border border-[#38bdf8]/60 bg-[#0b1120]/95 p-3 shadow-2xl">
          <div className="flex items-center justify-between border-b border-[#334155] pb-2 mb-2 text-xs font-bold text-[#7bd0ff]">
            <span><BookOpen className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Map Field Journal (Voice / Photo / Sketch / GPX / KML / ATAK CoT)' : 'Harita Üzerinde Saha Günlüğü & Çizim & Pusula'}</span>
            <button onClick={() => setShowJournalDrawer(false)} className="rounded p-0.5 text-[#94a3b8] hover:text-white"><X className="h-4 w-4" /></button>
          </div>
          <MapFieldJournalPanel
            isEn={isEn}
            hasWhisper={hasWhisper}
            onChanged={pushSavedPinsToIframe}
            onOpenMapPin={(la, lo, nt) => {
              setShowJournalDrawer(false);
              iframeRef.current?.contentWindow?.postMessage({ type: 'siginak_focus_pin', lat: la, lon: lo, note: nt }, '*');
            }}
          />
        </div>
      )}
      {showCompass && (
        <div className="absolute right-3 bottom-14 z-20 w-[92vw] max-w-[660px] max-h-[75vh] overflow-y-auto rounded-lg border border-[#f59e0b]/60 bg-[#0b1120]/95 shadow-2xl">
          <div className="flex items-center justify-between border-b border-[#334155] px-3 py-2 text-xs font-bold text-[#fcd34d]">
            <span><Compass className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'GPS-Free Sun, Shadow & Polaris Backup Compass' : 'GPS Çöktüğünde Güneş, Gölge & Kutup Yıldızı Pusulası'}</span>
            <button onClick={() => setShowCompass(false)} className="rounded p-0.5 text-[#94a3b8] hover:text-white"><X className="h-4 w-4" /></button>
          </div>
          <div className="p-2">
            <MorseAndCelestialPanel isEn={isEn} defaultMode="celestial" compact />
          </div>
        </div>
      )}
      <iframe
        id="siginak-map-iframe"
        ref={iframeRef}
        key={`${mapEpoch}-${lang}`}
        onLoad={() => {
          setIframeReady(true);
          try {
            iframeRef.current?.contentWindow?.postMessage({ type: 'siginak_theme', theme }, '*');
          } catch {}
          pushSavedPinsToIframe();
          if (pendingFocusRef.current) {
            const fp = pendingFocusRef.current;
            pendingFocusRef.current = null;
            setTimeout(() => {
              iframeRef.current?.contentWindow?.postMessage(
                { type: 'siginak_focus_pin', lat: fp.lat, lon: fp.lon, note: fp.note },
                '*',
              );
            }, 250);
          }
        }}
        src={`/harita/ACIL_HARITA_TR.html?lang=${lang}&theme=${initialThemeRef.current}&_r=${mapEpoch}`}
        title={isEn ? 'Turkey Emergency Map' : 'Türkiye Acil Durum Haritası'}
        className="h-full w-full flex-1 border-0 rounded"
        allow="geolocation"
      />
    </div>
  );
}
