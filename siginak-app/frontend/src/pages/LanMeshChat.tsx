import { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Battery,
  Bluetooth,
  Cable,
  Download,
  MapPin,
  MessageSquare,
  Navigation,
  Radio,
  RefreshCw,
  Send,
  ShieldCheck,
  Users,
  Wifi,
} from 'lucide-react';
import { QrCanvas } from '../components/QrCanvas';
import { ReticulumLxmfPanel } from '../components/ReticulumLxmfPanel';
import { CommunityBoardPanel } from '../components/CommunityBoardPanel';
import { useLang } from '../i18n';
import type { LanChatMsg, SystemSnapshot } from '../types';

interface MeshPort {
  path: string;
  label: string;
  known_lora_board?: string | null;
}

interface MeshNode {
  num: number;
  node_id: string;
  short_name: string;
  long_name: string;
  hw_model: string;
  battery_level?: number | null;
  voltage?: number | null;
  snr?: number | null;
  lat?: number | null;
  lon?: number | null;
  alt_m?: number | null;
  hops_away?: number | null;
  last_heard: number;
}

interface CasevacPin {
  id: string;
  callsign: string;
  team: string;
  role: string;
  triage: string;
  lat: number;
  lon: number;
  alt_m: number;
  message: string;
  cot_type: string;
  from_node: string;
  battery?: number | null;
  ts: number;
}

interface MeshHardwareProfile {
  model_id: number;
  model_code: string;
  name: string;
  mcu: string;
  radio: string;
  flash_method: string;
  usb_vid_pids: string;
  band_note: string;
}

interface MeshStatus {
  connected: boolean;
  mode: string;
  target?: string | null;
  last_error?: string | null;
  my_node_id: string;
  ports: MeshPort[];
  nodes: MeshNode[];
  casevac_pins: CasevacPin[];
  apk_present?: boolean;
  ble_service_uuid?: string;
}

function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin);
}

export function LanMeshChat({
  snap,
  focusSection,
  onToggleLan,
  onOpenMapPin,
  onOpenFieldForms,
}: {
  snap: SystemSnapshot;
  focusSection?: { section: string; nonce: number } | null;
  onToggleLan: (enable: boolean) => void;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
  onOpenFieldForms?: () => void;
}) {
  useEffect(() => {
    if (focusSection?.section === 'community') {
      setTimeout(() => {
        document.getElementById('community-board-section')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }, 60);
    }
  }, [focusSection?.nonce]);
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [msgs, setMsgs] = useState<LanChatMsg[]>([]);
  const [sender, setSender] = useState(isEn ? 'Operator-01' : 'Operatör-01');
  const [msgKind, setMsgKind] = useState<'msg' | 'pin' | 'alert'>('msg');
  const [coordInput, setCoordInput] = useState('');
  const [text, setText] = useState('');
  const [wsState, setWsState] = useState<'connecting' | 'open' | 'closed'>('connecting');
  const wsRef = useRef<WebSocket | null>(null);
  const chatScrollRef = useRef<HTMLDivElement | null>(null);

  // PH5-T01 Meshtastic Gateway State
  const [meshStatus, setMeshStatus] = useState<MeshStatus | null>(null);
  const [hwProfiles, setHwProfiles] = useState<MeshHardwareProfile[]>([]);
  const [showHwModal, setShowHwModal] = useState(false);
  const [meshTarget, setMeshTarget] = useState('sim');
  const [meshBusy, setMeshBusy] = useState(false);
  const [meshErr, setMeshErr] = useState('');
  const [bleNote, setBleNote] = useState('');
  const [loraMsg, setLoraMsg] = useState('');

  // CASEVAC TAKPacket Form State
  const [cvCallsign, setCvCallsign] = useState('SIGINAK-SAR-01');
  const [cvCoords, setCvCoords] = useState('39.9208, 32.8541');
  const [cvTriage, setCvTriage] = useState('KIRMIZI (T1)');
  const [cvCount, setCvCount] = useState('1');
  const [cvMsg, setCvMsg] = useState('');
  const [cvSyncField, setCvSyncField] = useState(true);
  const [cvFeedback, setCvFeedback] = useState('');

  const fetchMeshStatus = useCallback(async () => {
    try {
      const r = await fetch('/api/mesh/status');
      if (r.ok) {
        const j: MeshStatus = await r.json();
        setMeshStatus(j);
        if (!j.connected && j.ports.length > 0 && meshTarget === 'sim') {
          setMeshTarget(j.ports[0].path);
        }
      }
    } catch {}
  }, [meshTarget]);

  useEffect(() => {
    fetchMeshStatus();
    fetch('/api/mesh/hardware')
      .then((r) => r.json())
      .then((j) => {
        if (Array.isArray(j.profiles)) setHwProfiles(j.profiles);
      })
      .catch(() => {});
    const iv = setInterval(fetchMeshStatus, 4000);
    return () => clearInterval(iv);
  }, [fetchMeshStatus]);

  useEffect(() => {
    if (chatScrollRef.current) {
      chatScrollRef.current.scrollTop = chatScrollRef.current.scrollHeight;
    }
  }, [msgs.length]);

  useEffect(() => {
    fetch('/api/chat/history')
      .then((r) => r.json())
      .then((j) => {
        if (Array.isArray(j.messages)) setMsgs(j.messages);
      })
      .catch(() => {});

    let alive = true;
    let tmr: ReturnType<typeof setTimeout> | undefined;
    const connect = () => {
      if (!alive) return;
      setWsState('connecting');
      const proto = location.protocol === 'https:' ? 'wss' : 'ws';
      const ws = new WebSocket(`${proto}://${location.host}/api/lan-chat`);
      ws.onopen = () => setWsState('open');
      ws.onclose = () => {
        setWsState('closed');
        if (alive) tmr = setTimeout(connect, 2500);
      };
      ws.onerror = () => setWsState('closed');
      ws.onmessage = (ev) => {
        try {
          const m: LanChatMsg = JSON.parse(ev.data);
          setMsgs((prev) => (prev.some((x) => x.id === m.id) ? prev : [...prev, m]));
        } catch {}
      };
      wsRef.current = ws;
    };
    connect();
    return () => {
      alive = false;
      if (tmr) clearTimeout(tmr);
      wsRef.current?.close();
    };
  }, [snap.usb_root]);

  const sendMsg = () => {
    if (!text.trim() || !wsRef.current || wsRef.current.readyState !== WebSocket.OPEN) return;
    let lat: number | undefined;
    let lon: number | undefined;
    if (coordInput.trim()) {
      const m = coordInput.match(/(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)/);
      if (m) {
        const a = Number(m[1]), b = Number(m[2]);
        if (Number.isFinite(a) && Number.isFinite(b) && Math.abs(a) <= 90 && Math.abs(b) <= 180) {
          lat = a;
          lon = b;
        }
      }
    }
    const payload: LanChatMsg = {
      id: Date.now(),
      sender: sender.trim() || (isEn ? 'Guest' : 'Misafir'),
      text: text.trim(),
      kind: lat !== undefined && lon !== undefined ? (msgKind === 'alert' ? 'alert' : 'pin') : msgKind,
      ...(lat !== undefined && lon !== undefined ? { lat, lon } : {}),
      ts: new Date().toLocaleTimeString(isEn ? 'en-US' : 'tr-TR', { hour: '2-digit', minute: '2-digit' }),
    };
    wsRef.current.send(JSON.stringify(payload));
    setText('');
  };

  const connectMesh = async (tgt?: string) => {
    setMeshBusy(true);
    setMeshErr('');
    try {
      const r = await fetch('/api/mesh/connect', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ target: tgt ?? meshTarget }),
      });
      const j = await r.json();
      if (!r.ok || j.ok === false) {
        setMeshErr(j.error || (isEn ? 'Mesh connection failed' : 'Mesh bağlantısı başarısız'));
      } else {
        setMeshStatus(j);
      }
    } catch (e: unknown) {
      setMeshErr(String(e));
    } finally {
      setMeshBusy(false);
    }
  };

  const disconnectMesh = async () => {
    setMeshBusy(true);
    await fetch('/api/mesh/disconnect', { method: 'POST' }).catch(() => {});
    await fetchMeshStatus();
    setMeshBusy(false);
  };

  const connectWebBle = async () => {
    setMeshErr('');
    setBleNote('');
    const navAny = navigator as Navigator & { bluetooth?: { requestDevice: (opts: unknown) => Promise<any> } };
    if (!navAny.bluetooth) {
      setMeshErr(
        isEn
          ? 'Web Bluetooth requires HTTPS/Chromium (connect phone/laptop via HTTPS QR or use USB Serial / TCP).'
          : 'Web Bluetooth için HTTPS (Chromebook/Chrome/Android QR) gerekir; masaüstünde USB Seri veya TCP kullanın.',
      );
      return;
    }
    try {
      const svcUuid = '6ba1b218-15a8-461f-9fa8-5dcae273eafd';
      const fromUuid = '2c55e69e-4993-11ed-b878-0242ac120002';
      const numUuid = 'ed9da18c-a800-4f66-a670-aa7547e34453';
      const device = await navAny.bluetooth.requestDevice({ filters: [{ services: [svcUuid] }] });
      const server = await device.gatt.connect();
      const service = await server.getPrimaryService(svcUuid);
      const fromChar = await service.getCharacteristic(fromUuid);
      const fromNumChar = await service.getCharacteristic(numUuid).catch(() => null);
      setBleNote(`${isEn ? 'BLE Connected:' : 'BLE Bağlı:'} ${device.name || 'Meshtastic'}`);

      const forwardFrame = async (dv: DataView) => {
        if (!dv || dv.byteLength === 0) return;
        const arr = new Uint8Array(dv.buffer, dv.byteOffset, dv.byteLength);
        await fetch('/api/mesh/inject-frame', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ frame_b64: bytesToBase64(arr) }),
        }).catch(() => {});
      };

      if (fromNumChar) {
        await fromNumChar.startNotifications();
        fromNumChar.addEventListener('characteristicvaluechanged', async () => {
          try {
            const v = await fromChar.readValue();
            await forwardFrame(v);
            await fetchMeshStatus();
          } catch {}
        });
      }
      // Initial drain
      for (let i = 0; i < 6; i++) {
        const v = await fromChar.readValue();
        if (!v || v.byteLength === 0) break;
        await forwardFrame(v);
      }
      await fetchMeshStatus();
    } catch (e: unknown) {
      setMeshErr(String(e));
    }
  };

  const sendLoraText = async () => {
    if (!loraMsg.trim()) return;
    setMeshErr('');
    const r = await fetch('/api/mesh/send-text', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text: loraMsg.trim(), sender }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok || !j.ok) {
      setMeshErr(j.error || (isEn ? 'Connect serial/TCP/Sim gateway first' : 'Önce USB/TCP/Sim bağlantısı kurun'));
      return;
    }
    setLoraMsg('');
    fetchMeshStatus();
  };

  const fillBrowserGps = () => {
    if (!navigator.geolocation) return;
    navigator.geolocation.getCurrentPosition(
      (pos) => setCvCoords(`${pos.coords.latitude.toFixed(5)}, ${pos.coords.longitude.toFixed(5)}`),
      () => {},
      { enableHighAccuracy: true, timeout: 6000 },
    );
  };

  const sendCasevac = async () => {
    setMeshErr('');
    setCvFeedback('');
    const m = cvCoords.match(/(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)/);
    if (!m) {
      setMeshErr(isEn ? 'Enter valid lat, lon coordinates' : 'Geçerli enlem, boylam koordinatı girin');
      return;
    }
    const lat = Number(m[1]), lon = Number(m[2]);
    const r = await fetch('/api/mesh/send-casevac', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        callsign: cvCallsign,
        lat,
        lon,
        triage: cvTriage,
        patient_count: Number(cvCount) || 1,
        message: cvMsg,
        send_to_field: cvSyncField,
      }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok || !j.ok) {
      setMeshErr(j.error || (isEn ? 'Connect LoRa/Sim gateway first' : 'Önce LoRa USB/TCP/Simülasyon bağlantısını açın'));
      return;
    }
    setCvFeedback(
      isEn
        ? `TAKPacket CASEVAC broadcasted (#${j.msg_id}, ${j.bytes}B)`
        : `TAKPacket CASEVAC yayınlandı (#${j.msg_id}, ${j.bytes} bayt)`,
    );
    setCvMsg('');
    fetchMeshStatus();
  };

  const httpUrl = `http://${snap.lan_ip}:${snap.http_port}`;
  const httpsUrl = `https://${snap.lan_ip}:${snap.https_port}`;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[#334155] bg-[#111827] p-4">
        <div className="flex items-center gap-2">
          <Wifi className="h-5 w-5 text-[#38bdf8]" />
          <div>
            <h2 className="font-bold text-sm text-[#f8fafc]">
              {isEn ? 'Local Network (LAN / Hotspot), Meshtastic LoRa & Shelter Chat' : 'Yerel Ağ (LAN / Hotspot), Meshtastic LoRa & Sığınak İçi Sohbet'}
            </h2>
            <p className="text-xs text-[#94a3b8]">
              {isEn
                ? <>Binds only to <code>127.0.0.1</code> by default. Enable LAN for phones/tablets, or bridge USB/BLE/TCP LoRa Meshtastic nodes.</>
                : <>Varsayılan olarak yalnızca <code>127.0.0.1</code> dinler. Telefonlar için LAN açabilir veya USB/BLE/TCP Meshtastic LoRa telsiz bağlayabilirsiniz.</>}
            </p>
          </div>
        </div>
        <button
          onClick={() => onToggleLan(!snap.lan_enabled)}
          className={`rounded px-4 py-2 text-xs font-bold border ${snap.lan_enabled ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'}`}
        >
          {snap.lan_enabled ? (isEn ? 'Disable LAN Sharing' : 'LAN Paylaşımını Kapat') : (isEn ? 'Enable LAN & HTTPS Sharing' : 'LAN & HTTPS Paylaşımını Aç')}
        </button>
      </div>

      {/* Feature #9: Community LAN Sharing Board (/pano) */}
      <div id="community-board-section">
        <CommunityBoardPanel snap={snap} isEn={isEn} onOpenMapPin={onOpenMapPin} onPromoted={onOpenFieldForms} />
      </div>

      {/* PH5-T01 Meshtastic LoRa USB / BLE / TCP & TAKPacket CASEVAC Gateway */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-2.5">
          <div className="flex items-center gap-2">
            <Radio className="h-5 w-5 text-[#f59e0b]" />
            <div>
              <div className="flex items-center gap-2">
                <h3 className="font-bold text-sm text-[#f8fafc]">
                  {isEn ? 'Meshtastic LoRa USB / BLE Gateway & ATAK TAKPacket' : 'Meshtastic LoRa USB Seri / BLE Ağ Geçidi & ATAK TAKPacket'}
                </h3>
                <span className={`rounded px-2 py-0.5 font-mono text-[10px] font-bold ${
                  meshStatus?.connected ? 'bg-[#10b981]/20 text-[#56e5a9] border border-[#10b981]/40' : 'bg-[#334155]/50 text-[#cbd5e1]'
                }`}>
                  {meshStatus?.connected
                    ? `${meshStatus.mode.toUpperCase()} • ${meshStatus.target || meshStatus.my_node_id}`
                    : (isEn ? 'DISCONNECTED' : 'BAĞLI DEĞİL')}
                </span>
              </div>
              <p className="text-[11px] text-[#94a3b8]">
                {isEn
                  ? 'Direct 0x94 0xC3 Protobuf bridge (TEXT, POSITION, NODEINFO, ATAK_PLUGIN TAKPacket CASEVAC) + EU_868 hardware profiles.'
                  : 'Doğrudan 0x94 0xC3 Protobuf köprüsü (TEXT, POSITION, NODEINFO, ATAK_PLUGIN TAKPacket CASEVAC) + EU_868 donanım desteği.'}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setShowHwModal((v) => !v)}
              className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[11px] font-semibold text-[#cbd5e1] hover:border-[#38bdf8]"
            >
              {isEn ? 'Boards & UF2 Guide' : 'Donanım & UF2'} ({hwProfiles.length})
            </button>
            <a
              href="/api/mesh/export.cot"
              className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1.5 text-[11px] font-bold text-[#7bd0ff]"
            >
              <Download className="inline h-3.5 w-3.5 mr-1" />ATAK .cot
            </a>
          </div>
        </div>

        {/* Connection Controls */}
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1.5 flex-1 min-w-[230px]">
            <Cable className="h-4 w-4 text-[#38bdf8] shrink-0" />
            <input
              list="meshPortChoices"
              value={meshTarget}
              onChange={(e) => setMeshTarget(e.target.value)}
              placeholder="/dev/ttyUSB0, COM3, 127.0.0.1:4403 veya sim"
              className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-xs text-[#f8fafc]"
            />
            <datalist id="meshPortChoices">
              {(meshStatus?.ports || []).map((p) => (
                <option key={p.path} value={p.path}>{p.label}</option>
              ))}
              <option value="127.0.0.1:4403">TCP Meshtastic Portduino/WiFi (127.0.0.1:4403)</option>
              <option value="sim">{isEn ? 'Virtual LoRa Test Mode (Simulation)' : 'Sanal LoRa Test Modu (Simülasyon)'}</option>
            </datalist>
          </div>
          <button
            type="button"
            disabled={meshBusy}
            onClick={() => connectMesh()}
            className="rounded bg-[#10b981] px-3 py-1.5 text-xs font-bold text-[#0b1120] disabled:opacity-50"
          >
            {isEn ? 'Connect Port/TCP' : 'Port/TCP Bağlan'}
          </button>
          <button
            type="button"
            disabled={meshBusy}
            onClick={() => { setMeshTarget('sim'); connectMesh('sim'); }}
            className="rounded border border-[#f59e0b]/50 bg-[#f59e0b]/15 px-3 py-1.5 text-xs font-bold text-[#fcd34d]"
          >
            {isEn ? 'Sim Test' : 'Simülasyon'}
          </button>
          <button
            type="button"
            onClick={connectWebBle}
            className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-3 py-1.5 text-xs font-bold text-[#7bd0ff]"
          >
            <Bluetooth className="inline h-3.5 w-3.5 mr-1" />BLE
          </button>
          {meshStatus?.connected && (
            <button
              type="button"
              onClick={disconnectMesh}
              className="rounded border border-[#dc2626]/50 bg-[#dc2626]/15 px-2.5 py-1.5 text-xs font-bold text-[#fca5a5]"
            >
              {isEn ? 'Disconnect' : 'Kes'}
            </button>
          )}
          <button
            type="button"
            onClick={fetchMeshStatus}
            title={isEn ? 'Refresh USB ports' : 'USB portları tara'}
            className="rounded border border-[#334155] bg-[#0b1120] p-1.5 text-[#94a3b8] hover:text-[#f8fafc]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
        </div>

        {(meshErr || bleNote || cvFeedback) && (
          <div className="space-y-1 text-xs">
            {meshErr && <div className="rounded border border-[#dc2626]/50 bg-[#7f1d1d]/30 px-2.5 py-1.5 text-[#fca5a5]">{meshErr}</div>}
            {bleNote && <div className="rounded border border-[#38bdf8]/50 bg-[#0ea5e9]/15 px-2.5 py-1.5 text-[#7bd0ff]">{bleNote}</div>}
            {cvFeedback && <div className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2.5 py-1.5 text-[#56e5a9]">{cvFeedback}</div>}
          </div>
        )}

        {showHwModal && hwProfiles.length > 0 && (
          <div className="rounded border border-[#334155] bg-[#0b1120] p-3 grid grid-cols-1 md:grid-cols-2 gap-2 text-[11px]">
            {hwProfiles.map((hp) => (
              <div key={hp.model_id} className="rounded border border-[#1e293b] bg-[#111827] p-2 space-y-0.5">
                <div className="font-bold text-[#7bd0ff]">{hp.name}</div>
                <div className="text-[#cbd5e1]">{hp.mcu} • {hp.radio} • USB: <span className="font-mono">{hp.usb_vid_pids}</span></div>
                <div className="text-[#94a3b8]">{hp.flash_method} — {hp.band_note}</div>
              </div>
            ))}
          </div>
        )}

        {/* Active LoRa Nodes & Quick CASEVAC Trigger */}
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-3 pt-1">
          <div className="lg:col-span-6 space-y-2 rounded border border-[#1e293b] bg-[#0b1120] p-3">
            <div className="flex items-center justify-between text-xs font-bold text-[#f8fafc]">
              <span><Users className="inline h-3.5 w-3.5 mr-1 text-[#56e5a9]" />{isEn ? 'LoRa Mesh Nodes & Radio TX' : 'LoRa Düğümleri & Telsiz Gönderimi'} ({meshStatus?.nodes.length || 0})</span>
            </div>
            <div className="max-h-36 overflow-y-auto space-y-1.5">
              {(meshStatus?.nodes || []).length === 0 ? (
                <p className="text-[11px] text-[#94a3b8]">
                  {isEn ? 'No LoRa nodes heard yet. Connect USB/TCP or click Sim Test.' : 'Henüz LoRa düğümü duyulmadı. USB port seçin veya Simülasyon ile test edin.'}
                </p>
              ) : (
                (meshStatus?.nodes || []).map((n) => (
                  <div key={n.num} className="flex items-center justify-between gap-2 rounded border border-[#1e293b] bg-[#111827] px-2.5 py-1.5 text-[11px]">
                    <div>
                      <div className="font-semibold text-[#f8fafc]">{n.short_name || n.node_id} <span className="text-[#94a3b8] font-normal">({n.hw_model})</span></div>
                      <div className="font-mono text-[10px] text-[#94a3b8]">
                        {n.node_id}
                        {n.battery_level !== undefined && n.battery_level !== null && <> • <Battery className="inline h-2.5 w-2.5 text-[#56e5a9]" /> %{n.battery_level}</>}
                        {n.snr !== undefined && n.snr !== null && <> • SNR {n.snr.toFixed(1)}dB</>}
                      </div>
                    </div>
                    {typeof n.lat === 'number' && typeof n.lon === 'number' && onOpenMapPin && (
                      <button
                        type="button"
                        onClick={() => onOpenMapPin(n.lat!, n.lon!, `LoRa ${n.short_name || n.node_id}: ${n.long_name}`)}
                        className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2 py-0.5 text-[10px] font-bold text-[#fcd34d]"
                      >
                        <MapPin className="inline h-2.5 w-2.5 mr-0.5" />{isEn ? 'Map' : 'Harita'}
                      </button>
                    )}
                  </div>
                ))
              )}
            </div>
            <div className="flex gap-1.5 pt-1">
              <input
                value={loraMsg}
                onChange={(e) => setLoraMsg(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && sendLoraText()}
                placeholder={isEn ? 'Broadcast short LoRa text (<=200 chars)...' : 'LoRa kısa telsiz mesajı yayınla (<=200 krk)...'}
                className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-xs text-[#f8fafc]"
              />
              <button type="button" onClick={sendLoraText} className="rounded bg-[#38bdf8] px-3 py-1.5 text-xs font-bold text-[#0b1120]">
                <Send className="inline h-3 w-3 mr-1" />TX
              </button>
            </div>
          </div>

          <div className="lg:col-span-6 space-y-2 rounded border border-[#dc2626]/40 bg-[#7f1d1d]/10 p-3">
            <div className="flex items-center justify-between text-xs font-bold text-[#fca5a5]">
              <span><AlertTriangle className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'TAKPacket CASEVAC / Medical Evac Beacon' : 'TAKPacket CASEVAC / Acil Tıbbi Tahliye Pini'}</span>
              <span className="font-mono text-[10px] text-[#94a3b8]">PortNum 72</span>
            </div>
            <div className="grid grid-cols-2 gap-2 text-xs">
              <input
                value={cvCallsign}
                onChange={(e) => setCvCallsign(e.target.value)}
                placeholder={isEn ? 'Callsign' : 'Çağrı Kodu'}
                className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-xs text-[#f8fafc]"
              />
              <select
                value={cvTriage}
                onChange={(e) => setCvTriage(e.target.value)}
                className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-xs text-[#fcd34d]"
              >
                <option value="KIRMIZI (T1)">{isEn ? 'RED (T1 - Immediate)' : 'KIRMIZI (T1 - Acil)'}</option>
                <option value="SARI (T2)">{isEn ? 'YELLOW (T2 - Delayed)' : 'SARI (T2 - Geciktirilebilir)'}</option>
                <option value="YEŞİL (T3)">{isEn ? 'GREEN (T3 - Minor)' : 'YEŞİL (T3 - Hafif)'}</option>
              </select>
              <div className="flex gap-1">
                <input
                  value={cvCoords}
                  onChange={(e) => setCvCoords(e.target.value)}
                  placeholder="39.9208, 32.8541"
                  className="w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[11px] text-[#56e5a9]"
                />
                <button
                  type="button"
                  onClick={fillBrowserGps}
                  title={isEn ? 'Get GPS' : 'GPS Al'}
                  className="rounded border border-[#334155] bg-[#0b1120] px-1.5 text-[#38bdf8]"
                >
                  <Navigation className="h-3 w-3" />
                </button>
              </div>
              <input
                type="number"
                min={1}
                max={99}
                value={cvCount}
                onChange={(e) => setCvCount(e.target.value)}
                placeholder={isEn ? 'Casualties' : 'Yaralı Sayısı'}
                className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-xs text-[#f8fafc]"
              />
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={cvMsg}
                onChange={(e) => setCvMsg(e.target.value)}
                placeholder={isEn ? 'Injury / LZ note (e.g. crush injury, clear LZ)' : 'Durum / iniş alanı notu (örn. enkaz travma, helikopter uygun)'}
                className="flex-1 min-w-[160px] rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-xs text-[#f8fafc]"
              />
              <label className="flex items-center gap-1 text-[11px] text-[#cbd5e1]">
                <input type="checkbox" checked={cvSyncField} onChange={(e) => setCvSyncField(e.target.checked)} />
                {isEn ? 'Add to Field GeoJSON' : 'Saha GeoJSON'}
              </label>
              <button
                type="button"
                onClick={sendCasevac}
                className="rounded bg-[#dc2626] px-3 py-1.5 text-xs font-bold text-white hover:bg-[#b91c1c]"
              >
                {isEn ? 'Broadcast CASEVAC' : 'CASEVAC Yayınla'}
              </button>
            </div>

            {(meshStatus?.casevac_pins || []).length > 0 && (
              <div className="pt-1 space-y-1 max-h-24 overflow-y-auto">
                {meshStatus!.casevac_pins.map((cp) => (
                  <div key={cp.id} className="flex items-center justify-between rounded border border-[#dc2626]/40 bg-[#0b1120] px-2 py-1 text-[11px]">
                    <span className="text-[#fca5a5] truncate">
                      <b>{cp.callsign}</b> • {cp.triage} • {cp.message}
                    </span>
                    {onOpenMapPin && (
                      <button
                        type="button"
                        onClick={() => onOpenMapPin(cp.lat, cp.lon, `CASEVAC ${cp.callsign}: ${cp.message}`)}
                        className="ml-2 shrink-0 rounded bg-[#f59e0b]/20 px-1.5 py-0.5 text-[10px] font-bold text-[#fcd34d]"
                      >
                        Harita
                      </button>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* PH5-T02 Reticulum / LXMF Store-and-Forward + 2.4 kbps Codec2-Rate Voice Bridge */}
      <ReticulumLxmfPanel isEn={isEn} />

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="space-y-4 lg:col-span-6">
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
            <div className="font-bold text-sm text-[#f8fafc]">{isEn ? 'Phone Connection QR Codes' : 'Telefon Bağlantı QR Kodları'}</div>
            <div className="grid grid-cols-2 gap-4 text-center">
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 flex flex-col items-center">
                <div className="text-xs font-semibold text-[#cbd5e1]">{isEn ? '1. Fast HTTP Portal' : '1. Hızlı HTTP Portal'}</div>
                <QrCanvas value={httpUrl} size={140} />
                <div className="font-mono text-[11px] text-[#7bd0ff] break-all">{httpUrl}</div>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 flex flex-col items-center">
                <div className="text-xs font-semibold text-[#56e5a9]">{isEn ? '2. Live GPS & PWA HTTPS' : '2. Canlı GPS & PWA HTTPS'}</div>
                <QrCanvas value={httpsUrl} size={140} />
                <div className="font-mono text-[11px] text-[#56e5a9] break-all">{httpsUrl}</div>
              </div>
            </div>
            <a
              href="/api/cert"
              className="block w-full rounded border border-[#10b981]/40 bg-[#10b981]/15 py-2 text-center text-xs font-bold text-[#56e5a9]"
            >
              <ShieldCheck className="inline h-4 w-4 mr-1" />
              {isEn ? 'Download Android / iOS Local Root CA Certificate (.crt)' : 'Android / iOS Yerel Root CA Sertifikasını (.crt) İndir'}
            </a>
          </div>
        </div>

        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6 flex flex-col min-h-[460px] justify-between space-y-3">
          <div className="flex items-center justify-between border-b border-[#1e293b] pb-2">
            <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
              <MessageSquare className="h-4 w-4 text-[#38bdf8]" />
              <span>{isEn ? 'Shelter LAN + LoRa Mesh Chat' : 'Sığınak İçi LAN + LoRa Sohbet'}</span>
              <span className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${
                wsState === 'open' ? 'bg-[#10b981]/20 text-[#56e5a9]' : 'bg-[#f59e0b]/20 text-[#ffc174]'
              }`}>
                {wsState === 'open' ? (isEn ? 'CONNECTED' : 'BAĞLI') : (isEn ? 'RECONNECTING' : 'YENİDEN BAĞLANIYOR')}
              </span>
            </div>
            <input
              value={sender}
              onChange={(e) => setSender(e.target.value)}
              className="w-32 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-xs text-[#7bd0ff]"
            />
          </div>
          <div ref={chatScrollRef} className="flex-1 max-h-[340px] overflow-y-auto space-y-2 rounded border border-[#1e293b] bg-[#0b1120] p-3">
            {msgs.length === 0 && <p className="text-xs text-[#94a3b8]">{isEn ? 'Everyone connected on the local network or LoRa bridge can message here in real time.' : 'Aynı yerel ağa veya LoRa geçidine bağlanan herkes burada gerçek zamanlı haberleşebilir.'}</p>}
            {msgs.map((m) => {
              const hasCoord = typeof m.lat === 'number' && typeof m.lon === 'number' && Number.isFinite(m.lat) && Number.isFinite(m.lon);
              const isAlert = m.kind === 'alert';
              const isPin = m.kind === 'pin';
              return (
                <div
                  key={m.id}
                  className={`rounded border p-2.5 text-xs ${
                    isAlert
                      ? 'border-[#dc2626]/60 bg-[#7f1d1d]/20'
                      : isPin
                        ? 'border-[#f59e0b]/50 bg-[#78350f]/15'
                        : 'border-[#1e293b] bg-[#111827]'
                  }`}
                >
                  <div className="flex items-center justify-between gap-2 font-mono text-[10px] text-[#38bdf8]">
                    <div className="flex items-center gap-1.5">
                      <span>{m.sender}</span>
                      {isAlert && (
                        <span className="inline-flex items-center gap-0.5 rounded bg-[#dc2626]/20 px-1.5 py-0.5 text-[9px] font-bold text-[#fca5a5]">
                          <AlertTriangle className="h-2.5 w-2.5" />{isEn ? 'ALERT' : 'ACİL'}
                        </span>
                      )}
                      {isPin && (
                        <span className="inline-flex items-center gap-0.5 rounded bg-[#f59e0b]/20 px-1.5 py-0.5 text-[9px] font-bold text-[#fcd34d]">
                          <MapPin className="h-2.5 w-2.5" />{isEn ? 'PIN' : 'KONUM'}
                        </span>
                      )}
                    </div>
                    <span className="text-[#94a3b8]">{m.ts}</span>
                  </div>
                  <div className="mt-1 text-[#e2e8f0] whitespace-pre-wrap">{m.text}</div>
                  {hasCoord && (
                    <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 rounded bg-[#0b1120]/80 px-2 py-1 font-mono text-[11px] text-[#56e5a9]">
                      <span>{m.lat!.toFixed(5)}, {m.lon!.toFixed(5)}</span>
                      {onOpenMapPin && (
                        <button
                          onClick={() => onOpenMapPin(m.lat!, m.lon!, m.text)}
                          className="rounded border border-[#f59e0b]/50 bg-[#f59e0b]/15 px-2 py-0.5 text-[10px] font-bold text-[#fcd34d] hover:bg-[#f59e0b]/25"
                        >
                          <MapPin className="inline h-3 w-3 mr-1" />{isEn ? 'Open on Map' : 'Haritada Aç'}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
          <div className="space-y-2">
            <div className="flex flex-wrap gap-1.5 text-[11px]">
              {(['msg', 'pin', 'alert'] as const).map((k) => (
                <button
                  key={k}
                  type="button"
                  onClick={() => setMsgKind(k)}
                  className={`rounded border px-2 py-1 font-semibold ${
                    msgKind === k
                      ? k === 'alert'
                        ? 'border-[#dc2626] bg-[#dc2626]/20 text-[#fca5a5]'
                        : k === 'pin'
                          ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#fcd34d]'
                          : 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]'
                      : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'
                  }`}
                >
                  {k === 'msg' ? (isEn ? 'Message' : 'Mesaj') : k === 'pin' ? (isEn ? 'Coordinate Pin' : 'Koordinat Pini') : (isEn ? 'Emergency Alert' : 'Acil Uyarı')}
                </button>
              ))}
              <input
                value={coordInput}
                onChange={(e) => setCoordInput(e.target.value)}
                placeholder={isEn ? 'Optional lat, lon (e.g. 39.92, 32.85)' : 'İsteğe bağlı enlem, boylam (örn. 39.92, 32.85)'}
                className="flex-1 min-w-[190px] rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[11px] text-[#56e5a9]"
              />
            </div>
            <div className="flex gap-2">
              <input
                value={text}
                onChange={(e) => setText(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && sendMsg()}
                placeholder={isEn ? 'Send local message or coordinates...' : 'Yerel ağa mesaj veya koordinat yazın...'}
                className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-3 py-2 text-xs text-[#f8fafc]"
              />
              <button onClick={sendMsg} className="rounded bg-[#f59e0b] px-4 py-2 text-xs font-bold text-[#0b1120]">
                <Send className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Send' : 'Gönder'}
              </button>
              {onOpenFieldForms && (
                <button
                  type="button"
                  onClick={onOpenFieldForms}
                  className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-2 text-xs font-bold text-[#6ee7b7]"
                >
                  {isEn ? 'Field Forms' : 'Saha Formu'}
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
