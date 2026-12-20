import { useCallback, useEffect, useState } from 'react';
import {
  CloudRain,
  Compass,
  Download,
  FileText,
  MapPin,
  Radio,
  Satellite,
  Send,
  Upload,
} from 'lucide-react';

interface AprsStation {
  callsign: string;
  path: string;
  lat: number;
  lon: number;
  maidenhead: string;
  symbol: string;
  comment: string;
  temp_c?: number | null;
  ts: number;
}

interface SatDumpOverlay {
  id: string;
  rel_path: string;
  label: string;
  bounds: [number, number, number, number];
  opacity: number;
  enabled: boolean;
  size_bytes: number;
}

interface Ics213Message {
  id: string;
  incident_name: string;
  to: string;
  from_callsign: string;
  position: string;
  priority: string;
  subject: string;
  message: string;
  approved_by: string;
  maidenhead: string;
  winlink_txt: string;
  created_at: number;
}

interface SdrToolsState {
  openwebrx_8073?: boolean;
  direwolf_kiss_8001?: boolean;
  pat_winlink_8085?: boolean;
  satdump_on_usb?: boolean;
}

export function SdrAprsIcsPanel({
  isEn,
  onOpenMapPin,
}: {
  isEn: boolean;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
}) {
  const [tools, setTools] = useState<SdrToolsState>({});
  const [aprsList, setAprsList] = useState<AprsStation[]>([]);
  const [overlays, setOverlays] = useState<SatDumpOverlay[]>([]);
  const [icsList, setIcsList] = useState<Ics213Message[]>([]);

  const [aprsInput, setAprsInput] = useState(
    'TA2KK-9>APRS,WIDE1-1:!3955.25N/03251.25E_000/000t068Ankara Merkez İstasyonu',
  );
  const [gridInput, setGridInput] = useState('KM69kw');
  const [gridResult, setGridResult] = useState('');
  const [pushChat, setPushChat] = useState(true);

  const [satLabel, setSatLabel] = useState('Meteor-M2 IR');
  const [satBoundsStr, setSatBoundsStr] = useState('33.5, 23.0, 44.5, 47.0');

  const [incident, setIncident] = useState('AFET-OPERASYON-01');
  const [icsTo, setIcsTo] = useState('AFAD-MERKEZ');
  const [icsFrom, setIcsFrom] = useState('TA1SGN');
  const [icsPos, setIcsPos] = useState(isEn ? 'Radio Officer' : 'Haberleşme Amiri');
  const [icsPrio, setIcsPrio] = useState('IMMEDIATE');
  const [icsSubj, setIcsSubj] = useState('');
  const [icsBody, setIcsBody] = useState('');
  const [icsAuth, setIcsAuth] = useState('');
  const [icsCoords, setIcsCoords] = useState('39.9208, 32.8541');
  const [feedback, setFeedback] = useState('');
  const [errMsg, setErrMsg] = useState('');

  const refreshAll = useCallback(async () => {
    try {
      const [stR, apR, sdR, icR] = await Promise.all([
        fetch('/api/sdr/status').then((r) => r.json()),
        fetch('/api/sdr/aprs/list').then((r) => r.json()),
        fetch('/api/sdr/satdump/list').then((r) => r.json()),
        fetch('/api/sdr/ics213').then((r) => r.json()),
      ]);
      if (stR?.tools) setTools(stR.tools);
      if (Array.isArray(apR?.stations)) setAprsList(apR.stations);
      if (Array.isArray(sdR?.overlays)) setOverlays(sdR.overlays);
      if (Array.isArray(icR?.messages)) setIcsList(icR.messages);
    } catch {}
  }, []);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  const ingestAprs = async () => {
    setErrMsg('');
    setFeedback('');
    const r = await fetch('/api/sdr/aprs/ingest', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ lines: aprsInput, push_chat: pushChat }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok || !j.ok) {
      setErrMsg(j.error || 'APRS ayrıştırma hatası');
      return;
    }
    setFeedback(
      isEn ? `${j.ingested} APRS beacon(s) decoded & mapped.` : `${j.ingested} APRS paketi çözüldü ve harita katmanına eklendi.`,
    );
    refreshAll();
  };

  const convertMaidenhead = async () => {
    const r = await fetch(`/api/sdr/maidenhead?grid=${encodeURIComponent(gridInput.trim())}`);
    const j = await r.json().catch(() => ({}));
    if (r.ok && j.ok) {
      setGridResult(`${j.grid} -> ${Number(j.lat).toFixed(4)}, ${Number(j.lon).toFixed(4)}`);
    } else {
      setGridResult(isEn ? 'Invalid grid' : 'Geçersiz Maidenhead');
    }
  };

  const handleSatDumpFile = async (file: File | undefined) => {
    if (!file) return;
    setErrMsg('');
    const nums = satBoundsStr.split(',').map((s) => Number(s.trim()));
    const bounds = nums.length === 4 && nums.every(Number.isFinite) ? nums : [33.5, 23.0, 44.5, 47.0];
    const reader = new FileReader();
    reader.onload = async () => {
      const r = await fetch('/api/sdr/satdump/upload', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          filename: file.name,
          image_b64: String(reader.result || ''),
          label: satLabel || file.name,
          bounds,
        }),
      });
      const j = await r.json().catch(() => ({}));
      if (!r.ok || !j.ok) {
        setErrMsg(j.error || 'SatDump görseli yüklenemedi');
        return;
      }
      setFeedback(isEn ? 'SatDump overlay registered for Map.' : 'SatDump uydu görseli harita katmanı olarak kaydedildi.');
      refreshAll();
    };
    reader.readAsDataURL(file);
  };

  const saveIcs213 = async () => {
    setErrMsg('');
    setFeedback('');
    const m = icsCoords.match(/(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)/);
    const lat = m ? Number(m[1]) : undefined;
    const lon = m ? Number(m[2]) : undefined;
    const r = await fetch('/api/sdr/ics213', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        incident_name: incident,
        to: icsTo,
        from_callsign: icsFrom,
        position: icsPos,
        priority: icsPrio,
        subject: icsSubj,
        message: icsBody,
        approved_by: icsAuth,
        lat,
        lon,
      }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok || !j.ok) {
      setErrMsg(j.error || 'ICS-213 formu kaydedilemedi');
      return;
    }
    setIcsSubj('');
    setIcsBody('');
    setFeedback(isEn ? 'Winlink ICS-213 saved!' : 'Winlink ICS-213 mesajı diske kaydedildi!');
    refreshAll();
  };

  const downloadIcsTxt = (m: Ics213Message) => {
    const url = URL.createObjectURL(new Blob([m.winlink_txt], { type: 'text/plain;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `${m.id}.txt`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  return (
    <div className="space-y-4">
      {/* Local SDR Status Strip (loopback only, 0 external internet) */}
      <div className="tactical-panel rounded-xl p-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Radio className="h-5 w-5 text-[#38bdf8]" />
          <div>
            <h2 className="text-sm font-bold text-[#f8fafc]">
              {isEn ? 'Emergency SDR, Direwolf APRS, SatDump Weather & Pat Winlink ICS-213' : 'Acil Radyo / SDR Katmanı (OpenWebRX • Direwolf APRS • SatDump • Winlink ICS-213)'}
            </h2>
            <p className="text-xs text-[#94a3b8]">
              {isEn
                ? '100% local loopback SDR probes, APRS map pins, georeferenced SatDump satellite imagery & Winlink ICS-213 incident forms.'
                : 'Tamamen yerel SDR port denetimi, Direwolf APRS harita pinleri, SatDump uydu katmanı ve resmi ICS-213 afet mesaj şablonu.'}
            </p>
          </div>
        </div>
        <div className="flex flex-wrap gap-1.5 font-mono text-[10px]">
          <span className={`rounded border px-2 py-1 ${tools.openwebrx_8073 ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}>
            OpenWebRX :8073 {tools.openwebrx_8073 ? 'ON' : 'OFF'}
          </span>
          <span className={`rounded border px-2 py-1 ${tools.direwolf_kiss_8001 ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}>
            Direwolf :8001 {tools.direwolf_kiss_8001 ? 'ON' : 'OFF'}
          </span>
          <span className={`rounded border px-2 py-1 ${tools.pat_winlink_8085 ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}>
            Pat Winlink :8085 {tools.pat_winlink_8085 ? 'ON' : 'OFF'}
          </span>
          <span className={`rounded border px-2 py-1 ${tools.satdump_on_usb ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'}`}>
            SatDump USB {tools.satdump_on_usb ? 'HAZIR' : 'BOŞ'}
          </span>
        </div>
      </div>

      {(errMsg || feedback) && (
        <div className="text-xs space-y-1">
          {errMsg && <div className="rounded border border-[#dc2626]/50 bg-[#7f1d1d]/30 px-3 py-2 text-[#fca5a5]">{errMsg}</div>}
          {feedback && <div className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-2 text-[#56e5a9]">{feedback}</div>}
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        {/* APRS Decoder & Maidenhead Locator */}
        <div className="lg:col-span-6 tactical-panel rounded-xl p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h3 className="text-xs font-bold text-[#f8fafc]">
              <Compass className="inline h-4 w-4 mr-1 text-[#f59e0b]" />
              {isEn ? 'Direwolf APRS TNC2 Parser & Maidenhead Grid' : 'Direwolf APRS TNC2 Çözücü & Maidenhead Grid'}
            </h3>
            <a href="/api/sdr/aprs/export.geojson" className="font-mono text-[10px] text-[#7bd0ff] underline">GeoJSON</a>
          </div>
          <textarea
            rows={2}
            value={aprsInput}
            onChange={(e) => setAprsInput(e.target.value)}
            className="w-full rounded border border-[#334155] bg-[#0b1120] p-2 font-mono text-[11px] text-[#f8fafc]"
          />
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="flex items-center gap-1.5 text-xs text-[#cbd5e1]">
              <input type="checkbox" checked={pushChat} onChange={(e) => setPushChat(e.target.checked)} />
              {isEn ? 'Broadcast pin to LAN chat' : 'Sohbete harita pini at'}
            </label>
            <button type="button" onClick={ingestAprs} className="rounded bg-[#f59e0b] px-3 py-1.5 text-xs font-bold text-[#0b1120]">
              {isEn ? 'Decode & Map' : 'APRS Çöz & Haritaya Ekle'}
            </button>
          </div>
          <div className="flex items-center gap-2 border-t border-[#1e293b] pt-2 text-xs">
            <input
              value={gridInput}
              onChange={(e) => setGridInput(e.target.value)}
              placeholder="KM69kw"
              className="w-28 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-xs text-[#56e5a9]"
            />
            <button type="button" onClick={convertMaidenhead} className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-xs font-bold text-[#7bd0ff]">
              Grid → GPS
            </button>
            {gridResult && <span className="font-mono text-[11px] text-[#cbd5e1]">{gridResult}</span>}
          </div>

          <div className="max-h-36 overflow-y-auto space-y-1.5 pt-1">
            {aprsList.map((st) => (
              <div key={st.callsign} className="flex items-center justify-between rounded border border-[#1e293b] bg-[#0b1120] px-2.5 py-1.5 text-xs">
                <div>
                  <span className="font-bold text-[#7bd0ff]">{st.callsign}</span>
                  <span className="ml-2 font-mono text-[10px] text-[#56e5a9]">[{st.maidenhead}]</span>
                  {st.temp_c !== null && st.temp_c !== undefined && (
                    <span className="ml-2 font-mono text-[10px] text-[#fcd34d]">{st.temp_c}°C</span>
                  )}
                  <div className="text-[11px] text-[#cbd5e1]">{st.comment}</div>
                </div>
                {onOpenMapPin && (
                  <button
                    type="button"
                    onClick={() => onOpenMapPin(st.lat, st.lon, `APRS ${st.callsign}: ${st.comment}`)}
                    className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2 py-0.5 text-[10px] font-bold text-[#fcd34d]"
                  >
                    <MapPin className="inline h-3 w-3 mr-0.5" />Harita
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>

        {/* SatDump Weather Satellite Overlay */}
        <div className="lg:col-span-6 tactical-panel rounded-xl p-4 space-y-3">
          <h3 className="text-xs font-bold text-[#f8fafc]">
            <Satellite className="inline h-4 w-4 mr-1 text-[#56e5a9]" />
            {isEn ? 'SatDump Weather Satellite Map Overlay (NOAA / Meteor-M2)' : 'SatDump Hava Durumu Uydu Harita Katmanı (NOAA / Meteor-M2)'}
          </h3>
          <div className="grid grid-cols-2 gap-2 text-xs">
            <input
              value={satLabel}
              onChange={(e) => setSatLabel(e.target.value)}
              placeholder={isEn ? 'Pass Label' : 'Uydu Geçiş Adı'}
              className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#f8fafc]"
            />
            <input
              value={satBoundsStr}
              onChange={(e) => setSatBoundsStr(e.target.value)}
              placeholder="Güney, Batı, Kuzey, Doğu (33.5, 23, 44.5, 47)"
              className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[11px] text-[#56e5a9]"
            />
          </div>
          <label className="inline-flex cursor-pointer items-center gap-2 rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-1.5 text-xs font-bold text-[#56e5a9]">
            <Upload className="h-3.5 w-3.5" />
            <span>{isEn ? 'Load SatDump PNG/JPEG onto Map' : 'SatDump PNG/JPEG Görselini Haritaya Yükle'}</span>
            <input type="file" accept="image/png,image/jpeg,image/webp" className="hidden" onChange={(e) => handleSatDumpFile(e.target.files?.[0])} />
          </label>
          <p className="text-[11px] text-[#94a3b8]">
            {isEn
              ? "After registering an image here, toggle '🛰 SDR / SatDump' in Map Portal to inspect cloud/rain fronts & APRS pins."
              : "Buradan yüklenen uydu görüntüleri ve APRS istasyonları Harita Portalı üst çubuğundaki '🛰 SDR / SatDump' tuşuyla katman olarak bindirilir."}
          </p>
          <div className="max-h-36 overflow-y-auto space-y-1.5">
            {overlays.length === 0 ? (
              <p className="text-[11px] text-[#94a3b8]"><CloudRain className="inline h-3.5 w-3.5 mr-1" />Henüz kayıtlı SatDump hava durumu görseli yok.</p>
            ) : (
              overlays.map((ov) => (
                <div key={ov.id} className="flex items-center justify-between rounded border border-[#1e293b] bg-[#0b1120] px-2.5 py-1.5 text-xs">
                  <div>
                    <div className="font-semibold text-[#f8fafc]">{ov.label}</div>
                    <div className="font-mono text-[10px] text-[#94a3b8]">Sınır: [{ov.bounds.join(', ')}]</div>
                  </div>
                  <a href={`/api/sdr/satdump/image/${ov.rel_path}`} target="_blank" rel="noreferrer" className="text-[11px] font-bold text-[#7bd0ff] underline">
                    Önizle
                  </a>
                </div>
              ))
            )}
          </div>
        </div>
      </div>

      {/* Winlink ICS-213 Official Incident Message Builder */}
      <div className="tactical-panel rounded-xl p-4 space-y-3">
        <div className="flex items-center justify-between border-b border-[#1e293b] pb-2">
          <h3 className="text-xs font-bold text-[#f8fafc]">
            <FileText className="inline h-4 w-4 mr-1 text-[#a78bfa]" />
            {isEn ? 'Pat / Winlink ICS-213 General Incident Message Form' : 'Pat / Winlink ICS-213 Resmi Afet Haberleşme Mesaj Formu'}
          </h3>
          <span className="font-mono text-[10px] text-[#94a3b8]">{icsList.length} kayıtlı form</span>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-4 gap-2 text-xs">
          <input value={incident} onChange={(e) => setIncident(e.target.value)} placeholder="Olay Adı" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={icsTo} onChange={(e) => setIcsTo(e.target.value)} placeholder="Alıcı (To)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={icsFrom} onChange={(e) => setIcsFrom(e.target.value)} placeholder="Gönderen Çağrı Kodu" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#7bd0ff] font-mono" />
          <select value={icsPrio} onChange={(e) => setIcsPrio(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#fcd34d]">
            <option value="IMMEDIATE">IMMEDIATE (Acil)</option>
            <option value="PRIORITY">PRIORITY (Öncelikli)</option>
            <option value="ROUTINE">ROUTINE (Rutin)</option>
          </select>
          <input value={icsPos} onChange={(e) => setIcsPos(e.target.value)} placeholder="Görev / Pozisyon" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={icsAuth} onChange={(e) => setIcsAuth(e.target.value)} placeholder="Onaylayan Yetkili" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={icsCoords} onChange={(e) => setIcsCoords(e.target.value)} placeholder="GPS (39.92, 32.85)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#56e5a9]" />
          <input value={icsSubj} onChange={(e) => setIcsSubj(e.target.value)} placeholder="Konu (Subject)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
        </div>
        <div className="flex flex-wrap gap-2">
          <textarea
            rows={2}
            value={icsBody}
            onChange={(e) => setIcsBody(e.target.value)}
            placeholder={isEn ? 'ICS-213 Message body...' : 'ICS-213 resmi afet mesajı içeriği...'}
            className="flex-1 min-w-[260px] rounded border border-[#334155] bg-[#0b1120] p-2 text-xs text-[#f8fafc]"
          />
          <button type="button" onClick={saveIcs213} className="rounded bg-[#8b5cf6] px-4 py-2 text-xs font-bold text-white">
            <Send className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Save ICS-213' : 'ICS-213 Oluştur & Kaydet'}
          </button>
        </div>
        {icsList.length > 0 && (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-2 max-h-40 overflow-y-auto">
            {icsList.map((m) => (
              <div key={m.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs space-y-1">
                <div className="flex items-center justify-between font-mono text-[10px] text-[#c4b5fd]">
                  <span>[{m.priority}] {m.from_callsign} → {m.to} {m.maidenhead ? `(${m.maidenhead})` : ''}</span>
                  <button type="button" onClick={() => downloadIcsTxt(m)} className="text-[#7bd0ff] underline">
                    <Download className="inline h-3 w-3 mr-0.5" />.txt
                  </button>
                </div>
                <div className="font-bold text-[#f8fafc]">{m.subject}</div>
                <div className="text-[11px] text-[#cbd5e1] truncate">{m.message}</div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

