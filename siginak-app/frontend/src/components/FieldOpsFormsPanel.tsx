import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle, Building2, Camera, Download, Home, MapPin, Plus,
  RefreshCw, Search, Trash2, UserCheck, Users
} from 'lucide-react';
import { QrCanvas } from './QrCanvas';
import { compressImageToDataUrl } from '../utils/imageUtils';
import type { SystemSnapshot } from '../types';

export interface MissingPersonReport {
  id: string;
  fullName: string;
  ageGender: string;
  status: 'missing' | 'found_safe' | 'medical_care';
  lastSeenPlace: string;
  coords?: string;
  description: string;
  reporter: string;
  updatedAt: string;
}

export interface ShelterCapacityReport {
  id: string;
  name: string;
  coords?: string;
  capacityTotal: number;
  occupied: number;
  hasWater: boolean;
  hasPower: boolean;
  hasMed: boolean;
  needsNote: string;
  updatedAt: string;
}

export interface DamageAssessmentReport {
  id: string;
  structureName: string;
  severity: 'minor' | 'moderate' | 'severe_collapse' | 'life_signs';
  coords?: string;
  urgentNeeds: string;
  notes: string;
  photoDataUrl?: string;
  reporter: string;
  updatedAt: string;
}

export interface FieldReportsStore {
  version: number;
  updated_at: number;
  missing_persons: MissingPersonReport[];
  shelters: ShelterCapacityReport[];
  damage_reports: DamageAssessmentReport[];
}

const EMPTY_STORE: FieldReportsStore = {
  version: 1,
  updated_at: 0,
  missing_persons: [],
  shelters: [],
  damage_reports: [],
};

export function FieldOpsFormsPanel({
  snap,
  isEn,
  onOpenMapPin,
}: {
  snap: SystemSnapshot;
  isEn: boolean;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
}) {
  const [subTab, setSubTab] = useState<'missing' | 'shelter' | 'damage'>('missing');
  const [store, setStore] = useState<FieldReportsStore>(EMPTY_STORE);
  const [filterQ, setFilterQ] = useState('');
  const [syncMsg, setSyncMsg] = useState('');

  // Missing Person Form
  const [mpName, setMpName] = useState('');
  const [mpAge, setMpAge] = useState('');
  const [mpStatus, setMpStatus] = useState<'missing' | 'found_safe' | 'medical_care'>('missing');
  const [mpPlace, setMpPlace] = useState('');
  const [mpCoords, setMpCoords] = useState('');
  const [mpDesc, setMpDesc] = useState('');
  const [mpReporter, setMpReporter] = useState('');

  // Shelter Form
  const [shName, setShName] = useState('');
  const [shCoords, setShCoords] = useState('');
  const [shTotal, setShTotal] = useState('120');
  const [shOcc, setShOcc] = useState('45');
  const [shWater, setShWater] = useState(true);
  const [shPower, setShPower] = useState(true);
  const [shMed, setShMed] = useState(false);
  const [shNeeds, setShNeeds] = useState('');

  // Structural Damage Form
  const [dmName, setDmName] = useState('');
  const [dmSev, setDmSev] = useState<'minor' | 'moderate' | 'severe_collapse' | 'life_signs'>('moderate');
  const [dmCoords, setDmCoords] = useState('');
  const [dmNeeds, setDmNeeds] = useState('');
  const [dmNotes, setDmNotes] = useState('');
  const [dmPhoto, setDmPhoto] = useState('');
  const [dmReporter, setDmReporter] = useState('');
  const photoRef = useRef<HTMLInputElement>(null);

  const loadReports = async () => {
    try {
      const r = await fetch('/api/field/reports');
      if (r.ok) {
        const j = await r.json();
        setStore({
          version: 1,
          updated_at: j.updated_at || 0,
          missing_persons: Array.isArray(j.missing_persons) ? j.missing_persons : [],
          shelters: Array.isArray(j.shelters) ? j.shelters : [],
          damage_reports: Array.isArray(j.damage_reports) ? j.damage_reports : [],
        });
      }
    } catch {}
  };

  useEffect(() => {
    loadReports();
  }, [snap.usb_root]);

  const submitSingle = async (kind: 'missing' | 'shelter' | 'damage', item: any) => {
    setSyncMsg('');
    try {
      const r = await fetch('/api/field/reports', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ kind, item }),
      });
      const j = await r.json().catch(() => null);
      if (r.ok && j?.ok && j.store) {
        setStore(j.store);
        setSyncMsg(isEn ? 'Saved & queued for LAN peer merge.' : 'Saha raporu diske kaydedildi & LAN peer eşitlemesine hazır.');
      }
    } catch {}
  };

  const deleteSingle = async (kind: 'missing' | 'shelter' | 'damage', id: string) => {
    try {
      const r = await fetch('/api/field/reports', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ delete_kind: kind, delete_id: id }),
      });
      const j = await r.json().catch(() => null);
      if (r.ok && j?.ok && j.store) setStore(j.store);
    } catch {}
  };

  const handlePhotoUpload = async (f: File) => {
    try {
      const url = await compressImageToDataUrl(f, 960);
      setDmPhoto(url);
    } catch {}
  };

  const addMissing = () => {
    if (!mpName.trim()) return;
    const item: MissingPersonReport = {
      id: `mp_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
      fullName: mpName.trim(),
      ageGender: mpAge.trim(),
      status: mpStatus,
      lastSeenPlace: mpPlace.trim(),
      coords: mpCoords.trim() || undefined,
      description: mpDesc.trim(),
      reporter: mpReporter.trim(),
      updatedAt: new Date().toISOString(),
    };
    submitSingle('missing', item);
    setMpName(''); setMpAge(''); setMpPlace(''); setMpDesc('');
  };

  const toggleMissingStatus = (m: MissingPersonReport) => {
    const nextStatus = m.status === 'missing' ? 'found_safe' : (m.status === 'found_safe' ? 'medical_care' : 'missing');
    submitSingle('missing', { ...m, status: nextStatus, updatedAt: new Date().toISOString() });
  };

  const renderCoordPinBtn = (coords: string | undefined, label: string) => {
    if (!coords || !onOpenMapPin) return null;
    const m = coords.match(/(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)/);
    if (!m) return null;
    const la = Number(m[1]), lo = Number(m[2]);
    if (!Number.isFinite(la) || !Number.isFinite(lo)) return null;
    return (
      <button
        type="button"
        onClick={() => onOpenMapPin(la, lo, label)}
        className="ml-2 rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-1.5 py-0.5 text-[10px] font-bold text-[#fcd34d]"
      >
        <MapPin className="inline h-2.5 w-2.5 mr-0.5" />{isEn ? 'Map' : 'Harita'}
      </button>
    );
  };

  const addShelter = () => {
    if (!shName.trim()) return;
    const item: ShelterCapacityReport = {
      id: `sh_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
      name: shName.trim(),
      coords: shCoords.trim() || undefined,
      capacityTotal: Math.max(1, Number(shTotal) || 50),
      occupied: Math.max(0, Number(shOcc) || 0),
      hasWater: shWater,
      hasPower: shPower,
      hasMed: shMed,
      needsNote: shNeeds.trim(),
      updatedAt: new Date().toISOString(),
    };
    submitSingle('shelter', item);
    setShName(''); setShNeeds('');
  };

  const addDamage = () => {
    if (!dmName.trim()) return;
    const item: DamageAssessmentReport = {
      id: `dm_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
      structureName: dmName.trim(),
      severity: dmSev,
      coords: dmCoords.trim() || undefined,
      urgentNeeds: dmNeeds.trim(),
      notes: dmNotes.trim(),
      photoDataUrl: dmPhoto || undefined,
      reporter: dmReporter.trim(),
      updatedAt: new Date().toISOString(),
    };
    submitSingle('damage', item);
    setDmName(''); setDmNeeds(''); setDmNotes(''); setDmPhoto('');
  };

  const ql = filterQ.trim().toLowerCase();
  const filteredMissing = useMemo(
    () =>
      store.missing_persons.filter(
        (m) => !ql || `${m.fullName} ${m.lastSeenPlace} ${m.description}`.toLowerCase().includes(ql),
      ),
    [store.missing_persons, ql],
  );
  const filteredShelters = useMemo(
    () => store.shelters.filter((s) => !ql || `${s.name} ${s.needsNote}`.toLowerCase().includes(ql)),
    [store.shelters, ql],
  );
  const filteredDamage = useMemo(
    () =>
      store.damage_reports.filter(
        (d) => !ql || `${d.structureName} ${d.urgentNeeds} ${d.notes}`.toLowerCase().includes(ql),
      ),
    [store.damage_reports, ql],
  );

  const lanUrl = snap.lan_ip ? `http://${snap.lan_ip}:${snap.http_port}` : `http://127.0.0.1:${snap.http_port}`;

  return (
    <div className="space-y-4">
      {/* Header & GeoJSON Export + Mobile LAN Capture QR */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-wrap items-center justify-between gap-3">
        <div className="space-y-1 max-w-2xl">
          <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
            <Users className="h-4 w-4 text-[#f59e0b]" />
            {isEn
              ? 'Sahana / KoboToolbox Offline Field Forms (Missing Persons, Shelter Capacity & Rubble Damage)'
              : 'Sahana / KoboToolbox Çevrimdışı Saha Formu: Kayıp Kişi, Barınak Doluluk & Enkaz Hasarı'}
          </div>
          <div className="text-xs text-[#94a3b8]">
            {isEn
              ? 'Stored cleanly in SIGINAK_DURUM/saha_raporlari.json & auto-merged by ID when two devices sync via LAN or USB.'
              : 'Tüm kayıtlar SIGINAK_DURUM/saha_raporlari.json dosyasına yazılır; iki cihaz LAN veya USB üzerinden eşlendiğinde kimlik bazlı birleştirilir.'}
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <button
            type="button"
            onClick={loadReports}
            className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1]"
          >
            <RefreshCw className="h-3.5 w-3.5" /> {isEn ? 'Refresh' : 'Yenile'}
          </button>
          <a
            href="/api/field/export.geojson"
            download="siginak_saha_raporlari.geojson"
            className="inline-flex items-center gap-1 rounded border border-[#10b981]/50 bg-[#10b981]/15 px-3 py-1.5 font-bold text-[#6ee7b7]"
          >
            <Download className="h-3.5 w-3.5" /> {isEn ? 'Export Map GeoJSON' : 'Harita GeoJSON İndir'}
          </a>
        </div>
      </div>

      {/* Sub-navigation + Live Search + LAN Phone QR */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap gap-1.5 text-xs font-semibold">
          <button
            type="button"
            onClick={() => setSubTab('missing')}
            className={`rounded border px-3 py-1.5 ${subTab === 'missing' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <UserCheck className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Missing & Headcount (${store.missing_persons.length})` : `Kayıp Kişi & Yoklama (${store.missing_persons.length})`}
          </button>
          <button
            type="button"
            onClick={() => setSubTab('shelter')}
            className={`rounded border px-3 py-1.5 ${subTab === 'shelter' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Home className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Shelters & Capacity (${store.shelters.length})` : `Barınak Doluluk (${store.shelters.length})`}
          </button>
          <button
            type="button"
            onClick={() => setSubTab('damage')}
            className={`rounded border px-3 py-1.5 ${subTab === 'damage' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Building2 className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Damage / Rubble Reports (${store.damage_reports.length})` : `Enkaz / Hasar Bildirimi (${store.damage_reports.length})`}
          </button>
        </div>
        <div className="relative flex-1 min-w-[200px] max-w-xs">
          <Search className="h-3.5 w-3.5 text-[#64748b] absolute left-2.5 top-2.5" />
          <input
            value={filterQ}
            onChange={(e) => setFilterQ(e.target.value)}
            placeholder={isEn ? 'Filter person / shelter / district...' : 'Kişi / barınak / mahalle ara...'}
            className="w-full rounded border border-[#334155] bg-[#0b1120] pl-8 pr-3 py-1.5 text-xs text-[#f8fafc]"
          />
        </div>
      </div>

      {syncMsg && <div className="font-mono text-[11px] text-[#56e5a9]">{syncMsg}</div>}

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Form Area */}
        <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-5 text-xs">
          {subTab === 'missing' && (
            <div className="space-y-2.5">
              <div className="font-bold text-sm text-[#f8fafc]">
                {isEn ? 'Log Missing / Found Person' : 'Kayıp / Bulunan Kişi Kaydı'}
              </div>
              <input value={mpName} onChange={(e) => setMpName(e.target.value)} placeholder={isEn ? 'Full Name *' : 'Ad Soyad *'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <div className="grid grid-cols-2 gap-2">
                <input value={mpAge} onChange={(e) => setMpAge(e.target.value)} placeholder={isEn ? 'Age / Gender' : 'Yaş / Cinsiyet (34 E)'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
                <select value={mpStatus} onChange={(e) => setMpStatus(e.target.value as any)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]">
                  <option value="missing">{isEn ? 'MISSING' : 'KAYIP'}</option>
                  <option value="found_safe">{isEn ? 'FOUND / SAFE' : 'BULUNDU / GÜVENDE'}</option>
                  <option value="medical_care">{isEn ? 'HOSPITAL / TRIAGE' : 'SAĞLIK MERKEZİNDE'}</option>
                </select>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <input value={mpPlace} onChange={(e) => setMpPlace(e.target.value)} placeholder={isEn ? 'Last Seen Location' : 'Son Görüldüğü Yer'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
                <input value={mpCoords} onChange={(e) => setMpCoords(e.target.value)} placeholder="Lat, Lon (37.06, 37.38)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]" />
              </div>
              <textarea rows={2} value={mpDesc} onChange={(e) => setMpDesc(e.target.value)} placeholder={isEn ? 'Clothing, identifying features...' : 'Kıyafet, fiziksel özellikler, ekip/aile bilgisi...'} className="w-full rounded border border-[#334155] bg-[#0b1120] p-2 text-[#f8fafc]" />
              <input value={mpReporter} onChange={(e) => setMpReporter(e.target.value)} placeholder={isEn ? 'Reporter Name / Contact' : 'Bildiren Kişi / Telsiz Çağrı Kodu'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <button type="button" onClick={addMissing} className="w-full rounded bg-[#f59e0b] py-2 font-bold text-[#0b1120]">
                <Plus className="inline h-3.5 w-3.5 mr-1" /> {isEn ? 'Save Person Report' : 'Yoklama / Kayıp Kaydını Ekle'}
              </button>
            </div>
          )}

          {subTab === 'shelter' && (
            <div className="space-y-2.5">
              <div className="font-bold text-sm text-[#f8fafc]">
                {isEn ? 'Report Shelter / Camp Occupancy' : 'Barınak / Çadır Kent Doluluk Bildirimi'}
              </div>
              <input value={shName} onChange={(e) => setShName(e.target.value)} placeholder={isEn ? 'Shelter / School / Camp Name *' : 'Okul / Çadır Kent / Barınak Adı *'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <input value={shCoords} onChange={(e) => setShCoords(e.target.value)} placeholder="Koordinat Lat, Lon (opsiyonel)" className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]" />
              <div className="grid grid-cols-2 gap-2">
                <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Max Capacity' : 'Toplam Kapasite'}</div>
                  <input type="number" value={shTotal} onChange={(e) => setShTotal(e.target.value)} className="mt-1 w-full bg-transparent font-mono font-bold text-[#f8fafc]" />
                </label>
                <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Current Occupancy' : 'Mevcut Kişi Sayısı'}</div>
                  <input type="number" value={shOcc} onChange={(e) => setShOcc(e.target.value)} className="mt-1 w-full bg-transparent font-mono font-bold text-[#38bdf8]" />
                </label>
              </div>
              <div className="flex flex-wrap gap-3 text-[11px] text-[#cbd5e1]">
                <label className="flex items-center gap-1"><input type="checkbox" checked={shWater} onChange={(e) => setShWater(e.target.checked)} /> {isEn ? 'Water OK' : 'İçme Suyu'}</label>
                <label className="flex items-center gap-1"><input type="checkbox" checked={shPower} onChange={(e) => setShPower(e.target.checked)} /> {isEn ? 'Power/Gen OK' : 'Elektrik/Jeneratör'}</label>
                <label className="flex items-center gap-1"><input type="checkbox" checked={shMed} onChange={(e) => setShMed(e.target.checked)} /> {isEn ? 'Med Team' : 'Sağlık Ekibi'}</label>
              </div>
              <textarea rows={2} value={shNeeds} onChange={(e) => setShNeeds(e.target.value)} placeholder={isEn ? 'Urgent shelter shortages (blankets, infant formula...)' : 'Acil ihtiyaçlar (battaniye, bebek maması, jeneratör yakıtı...)'} className="w-full rounded border border-[#334155] bg-[#0b1120] p-2 text-[#f8fafc]" />
              <button type="button" onClick={addShelter} className="w-full rounded bg-[#0284c7] py-2 font-bold text-white">
                <Plus className="inline h-3.5 w-3.5 mr-1" /> {isEn ? 'Save Shelter Update' : 'Barınak Kapasitesini Kaydet'}
              </button>
            </div>
          )}

          {subTab === 'damage' && (
            <div className="space-y-2.5">
              <div className="font-bold text-sm text-[#f8fafc]">
                {isEn ? 'Structural Damage & Rubble Field Form' : 'Enkaz / Yapısal Hasar Saha Bildirimi'}
              </div>
              <input value={dmName} onChange={(e) => setDmName(e.target.value)} placeholder={isEn ? 'Building / Street / Sector *' : 'Bina / Sokak / Mahalle Adı *'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <div className="grid grid-cols-2 gap-2">
                <select value={dmSev} onChange={(e) => setDmSev(e.target.value as any)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]">
                  <option value="minor">{isEn ? 'Minor Damage' : 'Az Hasarlı'}</option>
                  <option value="moderate">{isEn ? 'Moderate / Unsafe Entry' : 'Orta Hasar (Girilmez)'}</option>
                  <option value="severe_collapse">{isEn ? 'SEVERE COLLAPSE / BLOCKED' : 'AĞIR GÖÇÜK / YOL KAPALI'}</option>
                  <option value="life_signs">{isEn ? 'SOS — VOICE / LIFE SIGNS' : 'ACİL — ENKAZ ALTI SES/BELİRTİ'}</option>
                </select>
                <input value={dmCoords} onChange={(e) => setDmCoords(e.target.value)} placeholder="Lat, Lon (37.06, 37.38)" className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]" />
              </div>
              <input value={dmNeeds} onChange={(e) => setDmNeeds(e.target.value)} placeholder={isEn ? 'Required Heavy Gear (Crane, K9, Jaws...)' : 'Gereken Ekipman (Vinç, K9, Kırıcı, Ambulans...)'} className="w-full rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
              <textarea rows={2} value={dmNotes} onChange={(e) => setDmNotes(e.target.value)} placeholder={isEn ? 'Gas leak, live wires, stair collapse notes...' : 'Doğalgaz kokusu, kopan elektrik hattı, geçiş engeli...'} className="w-full rounded border border-[#334155] bg-[#0b1120] p-2 text-[#f8fafc]" />
              <div className="flex items-center gap-2">
                <input ref={photoRef} type="file" accept="image/*" capture="environment" className="hidden" onChange={(e) => e.target.files?.[0] && handlePhotoUpload(e.target.files[0])} />
                <button type="button" onClick={() => photoRef.current?.click()} className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1]">
                  <Camera className="h-3.5 w-3.5" /> {dmPhoto ? (isEn ? 'Photo Attached ✓' : 'Foto Eklendi ✓') : (isEn ? 'Attach Compressed Photo' : 'Saha Fotosu Ekle (Offline)')}
                </button>
                <input value={dmReporter} onChange={(e) => setDmReporter(e.target.value)} placeholder={isEn ? 'Observer ID' : 'Ekip / Gözlemci'} className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]" />
              </div>
              <button type="button" onClick={addDamage} className="w-full rounded bg-[#dc2626] py-2 font-bold text-white">
                <AlertTriangle className="inline h-3.5 w-3.5 mr-1" /> {isEn ? 'Submit Damage Report' : 'Hasar / Enkaz Raporunu Kaydet'}
              </button>
            </div>
          )}

          {/* LAN Mobile Entry QR Box */}
          <div className="pt-3 border-t border-[#1e293b] flex items-center gap-3">
            <QrCanvas value={lanUrl} size={74} />
            <div className="text-[11px] text-[#94a3b8] leading-snug">
              <div className="font-bold text-[#7bd0ff]">{isEn ? 'Phone Mobile Form Access (Hotspot/LAN)' : 'Telefonla Saha Formuna Bağlan (Hotspot/LAN)'}</div>
              <div className="font-mono text-[#e2e8f0]">{lanUrl}</div>
              <div>{isEn ? 'Phones on Hotspot scan QR to submit mobile Kobo-style reports.' : 'Saha telefonları Wi-Fi üzerinden bu QR ile doğrudan mobil hasar/yoklama formu gönderebilir.'}</div>
            </div>
          </div>
        </div>

        {/* Live Records Feed */}
        <div className="space-y-2.5 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-7 text-xs max-h-[540px] overflow-y-auto">
          {subTab === 'missing' && filteredMissing.map((m) => (
            <div key={m.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 flex items-start justify-between gap-2">
              <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-bold text-sm text-[#f8fafc]">{m.fullName}</span>
                  {m.ageGender && <span className="text-[#94a3b8]">({m.ageGender})</span>}
                  <button
                    type="button"
                    onClick={() => toggleMissingStatus(m)}
                    className={`rounded px-2 py-0.5 text-[10px] font-bold ${
                      m.status === 'found_safe'
                        ? 'bg-[#10b981] text-[#0b1120]'
                        : m.status === 'medical_care'
                          ? 'bg-[#38bdf8] text-[#0b1120]'
                          : 'bg-[#ef4444] text-white'
                    }`}
                  >
                    {m.status === 'found_safe'
                      ? (isEn ? 'FOUND / SAFE ✓' : 'BULUNDU / GÜVENDE ✓')
                      : m.status === 'medical_care'
                        ? (isEn ? 'MEDICAL CARE' : 'SAĞLIK MERKEZİNDE')
                        : (isEn ? 'MISSING (Click to update)' : 'KAYIP (Güncellemek için tıkla)')}
                  </button>
                </div>
                <div className="text-[#cbd5e1]">
                  {m.lastSeenPlace && <span><MapPin className="inline h-3 w-3 text-[#f59e0b] mr-0.5" />{m.lastSeenPlace} </span>}
                  {m.coords && <span className="font-mono text-[#7bd0ff]">[{m.coords}]</span>}
                  {renderCoordPinBtn(m.coords, isEn ? `Missing/Check: ${m.fullName}` : `Kayıp/Yoklama: ${m.fullName}`)}
                </div>
                {m.description && <div className="text-[#94a3b8]">{m.description}</div>}
                <div className="text-[10px] font-mono text-[#64748b]">{m.reporter || '—'} • {m.updatedAt.slice(0, 16).replace('T', ' ')}</div>
              </div>
              <button type="button" onClick={() => deleteSingle('missing', m.id)} className="text-[#64748b] hover:text-[#ef4444]">
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}

          {subTab === 'shelter' && filteredShelters.map((s) => {
            const pct = Math.min(100, Math.round((s.occupied / Math.max(1, s.capacityTotal)) * 100));
            const avail = Math.max(0, s.capacityTotal - s.occupied);
            return (
              <div key={s.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2">
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="font-bold text-sm text-[#f8fafc]">{s.name}</div>
                    <div className="text-[11px] text-[#94a3b8] font-mono">
                      {s.occupied} / {s.capacityTotal} ({pct}% {isEn ? 'full' : 'dolu'} • <b className="text-[#56e5a9]">{avail} {isEn ? 'open spots' : 'boş yer'}</b>)
                      {s.coords && <span className="ml-2 text-[#7bd0ff]">[{s.coords}]</span>}
                      {renderCoordPinBtn(s.coords, isEn ? `Shelter: ${s.name} (${avail} free)` : `Barınak: ${s.name} (${avail} boş)`)}
                    </div>
                  </div>
                  <button type="button" onClick={() => deleteSingle('shelter', s.id)} className="text-[#64748b] hover:text-[#ef4444]">
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
                <div className="h-2 rounded-full bg-[#1e293b] overflow-hidden">
                  <div className={`h-full ${pct >= 90 ? 'bg-[#ef4444]' : pct >= 70 ? 'bg-[#f59e0b]' : 'bg-[#10b981]'}`} style={{ width: `${pct}%` }} />
                </div>
                <div className="flex flex-wrap gap-1.5 text-[10px] font-mono">
                  <span className={`rounded px-1.5 py-0.5 ${s.hasWater ? 'bg-[#0284c7]/25 text-[#7dd3fc]' : 'bg-[#ef4444]/25 text-[#fca5a5]'}`}>{s.hasWater ? (isEn ? '💧 Water OK' : '💧 Su OK') : (isEn ? '⛔ No Water' : '⛔ Su Yok')}</span>
                  <span className={`rounded px-1.5 py-0.5 ${s.hasPower ? 'bg-[#10b981]/25 text-[#6ee7b7]' : 'bg-[#ef4444]/25 text-[#fca5a5]'}`}>{s.hasPower ? (isEn ? '⚡ Power OK' : '⚡ Güç OK') : (isEn ? '⛔ No Power' : '⛔ Elektrik Yok')}</span>
                  <span className={`rounded px-1.5 py-0.5 ${s.hasMed ? 'bg-[#10b981]/25 text-[#6ee7b7]' : 'bg-[#1e293b] text-[#94a3b8]'}`}>{s.hasMed ? (isEn ? '🏥 Medical Team' : '🏥 Sağlık Ekibi') : (isEn ? 'No Medic' : 'Sağlık Yok')}</span>
                </div>
                {s.needsNote && <div className="text-[#fde68a]">{isEn ? 'Needs' : 'İhtiyaç'}: {s.needsNote}</div>}
              </div>
            );
          })}

          {subTab === 'damage' && filteredDamage.map((d) => (
            <div key={d.id} className={`rounded border p-3 flex items-start justify-between gap-3 ${
              d.severity === 'life_signs'
                ? 'border-[#ef4444] bg-[#450a0a]/45'
                : d.severity === 'severe_collapse'
                  ? 'border-[#f59e0b]/70 bg-[#451a03]/30'
                  : 'border-[#1e293b] bg-[#0b1120]'
            }`}>
              <div className="space-y-1 flex-1 min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-bold text-sm text-[#f8fafc]">{d.structureName}</span>
                  <span className={`rounded px-2 py-0.5 text-[10px] font-bold ${
                    d.severity === 'life_signs' ? 'bg-[#dc2626] text-white' :
                    d.severity === 'severe_collapse' ? 'bg-[#f59e0b] text-[#0b1120]' :
                    d.severity === 'moderate' ? 'bg-[#0284c7] text-white' : 'bg-[#10b981] text-[#0b1120]'
                  }`}>
                    {d.severity.toUpperCase()}
                  </span>
                </div>
                {d.coords && (
                  <div className="font-mono text-[11px] text-[#7bd0ff]">
                    <MapPin className="inline h-3 w-3 mr-0.5" />{d.coords}
                    {renderCoordPinBtn(d.coords, `Hasar (${d.severity}): ${d.structureName}`)}
                  </div>
                )}
                {d.urgentNeeds && <div className="text-[#fca5a5]"><b>{isEn ? 'Urgent Needs' : 'Ekipman/İhtiyaç'}:</b> {d.urgentNeeds}</div>}
                {d.notes && <div className="text-[#e2e8f0]">{d.notes}</div>}
                <div className="text-[10px] font-mono text-[#64748b]">{d.reporter || '—'} • {d.updatedAt.slice(0, 16).replace('T', ' ')}</div>
              </div>
              {d.photoDataUrl && <img src={d.photoDataUrl} alt="field" className="h-16 w-16 rounded object-cover border border-[#334155] shrink-0" />}
              <button type="button" onClick={() => deleteSingle('damage', d.id)} className="text-[#64748b] hover:text-[#ef4444]">
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}

          {((subTab === 'missing' && filteredMissing.length === 0) ||
            (subTab === 'shelter' && filteredShelters.length === 0) ||
            (subTab === 'damage' && filteredDamage.length === 0)) && (
            <div className="rounded border border-dashed border-[#334155] p-8 text-center text-[#94a3b8]">
              {isEn ? 'No field records in this category yet. Submit a report on the left.' : 'Bu kategoride henüz saha raporu yok. Sol panelden ekleyin.'}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

