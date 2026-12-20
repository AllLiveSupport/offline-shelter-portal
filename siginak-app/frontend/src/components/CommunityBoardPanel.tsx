import { useEffect, useState } from 'react';
import { ArrowUpRight, CheckCircle2, MapPin, QrCode, RefreshCw, Send, Trash2 } from 'lucide-react';
import { QrCanvas } from './QrCanvas';
import type { CommunityPost, SystemSnapshot } from '../types';

export function CommunityBoardPanel({
  snap,
  isEn,
  onOpenMapPin,
  onPromoted,
}: {
  snap: SystemSnapshot;
  isEn: boolean;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
  onPromoted?: () => void;
}) {
  const [posts, setPosts] = useState<CommunityPost[]>([]);
  const [sender, setSender] = useState('');
  const [category, setCategory] = useState('note');
  const [text, setText] = useState('');
  const [coords, setCoords] = useState('');
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState('');

  const panoUrl = `${snap.lan_enabled ? `http://${snap.lan_ip}:${snap.http_port}` : `http://127.0.0.1:${snap.http_port}`}/pano`;

  const load = async () => {
    try {
      const r = await fetch('/api/community/posts');
      if (r.ok) {
        const j = await r.json();
        setPosts(j.posts || []);
      }
    } catch {}
  };

  useEffect(() => {
    load();
    const id = setInterval(load, 8000);
    return () => clearInterval(id);
  }, []);

  const submit = async () => {
    if (!text.trim()) return;
    setBusy(true);
    setMsg('');
    try {
      let lat: number | undefined;
      let lon: number | undefined;
      const m = coords.match(/(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)/);
      if (m) {
        lat = Number(m[1]);
        lon = Number(m[2]);
      }
      const r = await fetch('/api/community/posts', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          sender: sender.trim() || (isEn ? 'Control Desk' : 'Komuta Masası'),
          category,
          text: text.trim(),
          lat,
          lon,
        }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        setText('');
        load();
        setMsg(isEn ? 'Posted to neighborhood board & map!' : 'Topluluk panosuna ve haritaya eklendi!');
      } else {
        setMsg(j.error || 'Error');
      }
    } finally {
      setBusy(false);
    }
  };

  const managePost = async (id: string, action: 'promote' | 'delete') => {
    const r = await fetch('/api/community/posts/manage', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, action }),
    });
    const j = await r.json();
    if (j?.ok) {
      setPosts(j.posts || []);
      if (action === 'promote') {
        setMsg(isEn ? 'Promoted into official Field Operations Reports!' : 'Bildirim resmi Saha Raporları & Hasar formuna aktarıldı!');
        onPromoted?.();
      }
    }
  };

  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="lg:col-span-4 flex flex-col items-center justify-center rounded-lg border border-[#334155] bg-[#0b1120] p-4 text-center space-y-2">
          <div className="text-xs font-bold text-[#ffc174] flex items-center gap-1.5">
            <QrCode className="h-4 w-4 text-[#f59e0b]" />
            {isEn ? 'Mobile Community Intake (/pano)' : 'Telefonlardan Mahalle Paylaşım QR (/pano)'}
          </div>
          <QrCanvas value={panoUrl} size={136} />
          <div className="font-mono text-[10px] text-[#7bd0ff] break-all">{panoUrl}</div>
          <p className="text-[11px] text-[#94a3b8]">
            {isEn
              ? 'Phones on Wi-Fi hotspot scan this QR to submit notes, GPS location, photos or voice alerts directly to this board and map without internet.'
              : 'Wi-Fi Hotspot ağındaki telefonlar bu QR kodu okutarak internet olmadan konum, fotoğraf, sesli ihbar ve not gönderebilir.'}
          </p>
          <a
            href="/pano"
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 rounded border border-[#38bdf8]/40 px-2.5 py-1 text-[11px] font-semibold text-[#7bd0ff]"
          >
            <ArrowUpRight className="h-3 w-3" />{isEn ? 'Open Mobile /pano Preview' : '/pano Mobil Sayfasını Önizle'}
          </a>
        </div>

        <div className="lg:col-span-8 space-y-2.5 text-xs">
          <div className="flex items-center justify-between">
            <span className="font-bold text-sm text-[#f8fafc]">
              {isEn ? 'Neighborhood / Shelter Coordination Board (LAN)' : 'Topluluk Paylaşım Panosu & Komuta Akışı (LAN)'}
            </span>
            <button type="button" onClick={load} className="rounded border border-[#334155] px-2 py-1 text-[11px] text-[#cbd5e1]">
              <RefreshCw className="inline h-3 w-3 mr-1" />{isEn ? 'Refresh' : 'Yenile'}
            </button>
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
            <input value={sender} onChange={(e) => setSender(e.target.value)} placeholder={isEn ? 'Sender / Apt / Team' : 'Gönderen / Blok / Ekip'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
            <select value={category} onChange={(e) => setCategory(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]">
              <option value="sos">🚨 Yardım / Acil İhbar</option>
              <option value="water_safe">💧 Temiz Su / Güvenli Nokta</option>
              <option value="hazard">⚠️ Yol Kapalı / Tehlike</option>
              <option value="shelter">🏕️ Sığınak / Erzak Durumu</option>
              <option value="missing">🔍 Kayıp / Bulundu</option>
              <option value="note">📝 Genel Mahalle Notu</option>
            </select>
            <input value={coords} onChange={(e) => setCoords(e.target.value)} placeholder="41.015, 28.979 (opsiyonel)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#7bd0ff]" />
          </div>
          <div className="flex gap-2">
            <input
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && submit()}
              placeholder={isEn ? 'Broadcast local update, supply location or hazard...' : 'Mahalle veya sığınak duyurusu / ihbarı yazın...'}
              className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#f8fafc]"
            />
            <button type="button" disabled={busy} onClick={submit} className="rounded bg-[#f59e0b] px-4 py-2 font-bold text-[#0b1120]">
              <Send className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Post' : 'Yayınla'}
            </button>
          </div>
          {msg && <div className="text-[11px] text-[#56e5a9]">{msg}</div>}

          <div className="max-h-96 overflow-y-auto space-y-2 pt-1">
            {posts.map((p) => (
              <div key={p.id} className="rounded-lg border border-[#1e293b] bg-[#0b1120] p-3 space-y-1.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${p.category === 'sos' ? 'bg-[#7f1d1d] text-[#fecaca]' : 'bg-[#1e293b] text-[#7bd0ff]'}`}>
                      {p.category.toUpperCase()}
                    </span>
                    <span className="font-bold text-[#ffc174]">{p.sender}</span>
                    <span className="font-mono text-[10px] text-[#64748b]">{new Date(p.created_at * 1000).toLocaleString()}</span>
                  </div>
                  <div className="flex items-center gap-1.5">
                    {p.lat != null && p.lon != null && onOpenMapPin && (
                      <button type="button" onClick={() => onOpenMapPin(p.lat!, p.lon!, p.sender)} className="rounded border border-[#38bdf8]/40 px-2 py-0.5 text-[10px] text-[#7bd0ff]">
                        <MapPin className="inline h-3 w-3 mr-0.5" />{isEn ? 'Map' : 'Haritada Gör'}
                      </button>
                    )}
                    {!p.promoted_to_field ? (
                      <button type="button" onClick={() => managePost(p.id, 'promote')} className="rounded border border-[#10b981]/50 bg-[#10b981]/10 px-2 py-0.5 text-[10px] font-bold text-[#56e5a9]">
                        <CheckCircle2 className="inline h-3 w-3 mr-0.5" />{isEn ? 'Promote to Field Forms' : 'Saha Formuna Aktar'}
                      </button>
                    ) : (
                      <span className="text-[10px] text-[#56e5a9] font-mono">✓ Saha Raporunda</span>
                    )}
                    <button type="button" onClick={() => managePost(p.id, 'delete')} className="text-[#fca5a5] px-1">
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
                {p.text && <p className="text-xs text-[#e2e8f0] whitespace-pre-wrap">{p.text}</p>}
                {p.photo_data_url && <img src={p.photo_data_url} alt={p.sender} className="max-h-40 rounded border border-[#334155]" />}
                {p.audio_wav_b64 && <audio controls src={p.audio_wav_b64} className="w-full h-8" />}
              </div>
            ))}
            {posts.length === 0 && (
              <div className="rounded border border-dashed border-[#334155] p-5 text-center text-[#94a3b8]">
                {isEn ? 'No LAN community messages yet.' : 'Henüz LAN topluluk paylaşımı yok. QR ile bağlanan telefonlar buradan bildirim gönderebilir.'}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

