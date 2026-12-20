import { useEffect, useMemo, useRef, useState } from 'react';
import {
  FileJson, HeartPulse, KeyRound, Lock, Plus, Printer, QrCode,
  ShieldCheck, Snowflake, Trash2, Unlock, Upload, UserPlus
} from 'lucide-react';
import { QrCanvas } from './QrCanvas';
import {
  base64ToBytes, bytesToBase64, decryptVaultBlob, encryptVaultBlob, encryptVaultBytes
} from '../utils/sgvault';
import {
  BLOOD_TYPES, buildCompactEmergencyQr, buildFhirR4Bundle, calcDaysToExpiry,
  FAMILY_VAULT_FILENAME, FamilyHealthVaultData, FamilyMember, MedStockItem,
  parseCompactEmergencyQr
} from '../utils/familyFhir';

export interface StockDraft {
  name: string;
  activeIngredient: string;
  gtin: string;
  lot?: string;
  expiryIso?: string;
}

interface FamilyHealthVaultProps {
  isEn: boolean;
  pendingStockDraft?: StockDraft | null;
  onConsumeStockDraft?: () => void;
}

const EMPTY_VAULT: FamilyHealthVaultData = {
  version: 1,
  updatedAt: new Date().toISOString(),
  members: [],
  medStock: [],
};

export function FamilyHealthVault({
  isEn,
  pendingStockDraft,
  onConsumeStockDraft,
}: FamilyHealthVaultProps) {
  const [vaultExistsOnDisk, setVaultExistsOnDisk] = useState(false);
  const [unlocked, setUnlocked] = useState(false);
  const [passphrase, setPassphrase] = useState('');
  const [busy, setBusy] = useState(false);
  const [statusMsg, setStatusMsg] = useState('');
  const [dirty, setDirty] = useState(false);

  const [data, setData] = useState<FamilyHealthVaultData>(EMPTY_VAULT);
  const [selectedId, setSelectedId] = useState<string>('');
  const [qrEncryptedMode, setQrEncryptedMode] = useState(false);
  const [encryptedQrValue, setEncryptedQrValue] = useState('');
  const [importQrText, setImportQrText] = useState('');
  const [showImportQr, setShowImportQr] = useState(false);
  const [pocketCardOpen, setPocketCardOpen] = useState(false);
  const [rallyPoint, setRallyPoint] = useState(() => localStorage.getItem('siginak_rally_point') || 'Mahalle Toplanma Alanı / Okul Bahçesi');
  const [cardPinLocked, setCardPinLocked] = useState(false);
  const [cardPinInput, setCardPinInput] = useState('');

  // New / Edit Member State
  const [showMemberForm, setShowMemberForm] = useState(false);
  const [editId, setEditId] = useState<string | null>(null);
  const [mName, setMName] = useState('');
  const [mDob, setMDob] = useState('');
  const [mBlood, setMBlood] = useState('0 Rh+');
  const [mAllergies, setMAllergies] = useState('');
  const [mChronic, setMChronic] = useState('');
  const [mMeds, setMMeds] = useState('');
  const [mImm, setMImm] = useState('');
  const [mContact, setMContact] = useState('');
  const [mNotes, setMNotes] = useState('');

  // Stock Tracker Form
  const [sName, setSName] = useState('');
  const [sActive, setSActive] = useState('');
  const [sGtin, setSGtin] = useState('');
  const [sLot, setSLot] = useState('');
  const [sExpiry, setSExpiry] = useState('');
  const [sQty, setSQty] = useState('1 Kutu');
  const [sStorage, setSStorage] = useState<'room' | 'cold_2_8' | 'dark_dry'>('room');
  const [sNotes, setSNotes] = useState('');

  const fhirFileRef = useRef<HTMLInputElement>(null);

  const checkVaultPresence = async () => {
    try {
      const r = await fetch('/api/vault/files');
      if (!r.ok) return;
      const j = await r.json();
      const files: { name: string }[] = j.files || [];
      setVaultExistsOnDisk(files.some((f) => f.name === FAMILY_VAULT_FILENAME));
    } catch {}
  };

  useEffect(() => {
    checkVaultPresence();
  }, []);

  useEffect(() => {
    if (!pendingStockDraft) return;
    setSName(pendingStockDraft.name || '');
    setSActive(pendingStockDraft.activeIngredient || '');
    setSGtin(pendingStockDraft.gtin || '');
    setSLot(pendingStockDraft.lot || '');
    setSExpiry(pendingStockDraft.expiryIso || '');
    onConsumeStockDraft?.();
  }, [pendingStockDraft, onConsumeStockDraft]);

  const selectedMember = useMemo(
    () => data.members.find((m) => m.id === selectedId) || data.members[0] || null,
    [data.members, selectedId],
  );

  // Generate encrypted QR payload on demand when selected member or passphrase changes
  useEffect(() => {
    let alive = true;
    if (!qrEncryptedMode || !selectedMember || passphrase.length < 4) {
      setEncryptedQrValue('');
      return;
    }
    const rawJson = new TextEncoder().encode(JSON.stringify(selectedMember));
    encryptVaultBytes(rawJson, `card_${selectedMember.id}.json`, 'application/json', passphrase)
      .then((bytes) => {
        if (alive) setEncryptedQrValue(`SGV1:${bytesToBase64(bytes)}`);
      })
      .catch(() => {
        if (alive) setEncryptedQrValue('');
      });
    return () => {
      alive = false;
    };
  }, [qrEncryptedMode, selectedMember, passphrase]);

  const handleUnlockExisting = async () => {
    if (!passphrase) {
      setStatusMsg(isEn ? 'Enter your vault passphrase.' : 'Lütfen kasa parolanızı girin.');
      return;
    }
    setBusy(true);
    setStatusMsg('');
    try {
      const r = await fetch(`/api/vault/file/${encodeURIComponent(FAMILY_VAULT_FILENAME)}`);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const buf = await r.arrayBuffer();
      const dec = await decryptVaultBlob(buf, passphrase);
      const parsed = JSON.parse(new TextDecoder().decode(dec.bytes)) as FamilyHealthVaultData;
      const clean: FamilyHealthVaultData = {
        version: 1,
        updatedAt: parsed.updatedAt || new Date().toISOString(),
        members: Array.isArray(parsed.members) ? parsed.members : [],
        medStock: Array.isArray(parsed.medStock) ? parsed.medStock : [],
      };
      setData(clean);
      if (clean.members.length > 0) setSelectedId(clean.members[0].id);
      setUnlocked(true);
      setDirty(false);
      setStatusMsg(isEn ? 'Encrypted family health vault unlocked locally.' : 'Şifreli aile sağlık kasası tarayıcı içinde açıldı.');
    } catch {
      setStatusMsg(isEn ? 'Wrong passphrase or corrupt .sgvault file.' : 'Parola hatalı veya .sgvault dosyası açılamadı.');
    }
    setBusy(false);
  };

  const handleCreateNewVault = () => {
    if (passphrase.length < 4) {
      setStatusMsg(isEn ? 'Set at least a 4-char passphrase first (8+ recommended).' : 'Önce en az 4 karakterli bir parola belirleyin (8+ önerilir).');
      return;
    }
    setData({ version: 1, updatedAt: new Date().toISOString(), members: [], medStock: [] });
    setUnlocked(true);
    setDirty(true);
    setShowMemberForm(true);
    setStatusMsg(isEn ? 'New encrypted vault initialized in memory. Click Save to write AES-256-GCM to USB.' : 'Yeni kasa bellekte açıldı. Diske yazmak için Şifrele & Kaydet butonunu kullanın.');
  };

  const handleSaveVault = async () => {
    if (passphrase.length < 4) {
      setStatusMsg(isEn ? 'Enter a passphrase (>=4 chars) to encrypt.' : 'Şifreleme için en az 4 karakterli parola girin.');
      return;
    }
    setBusy(true);
    setStatusMsg('');
    try {
      const next: FamilyHealthVaultData = { ...data, updatedAt: new Date().toISOString() };
      const raw = new TextEncoder().encode(JSON.stringify(next));
      const blob = await encryptVaultBlob(raw, 'family_health_vault.json', 'application/json', passphrase);
      const r = await fetch(
        `/api/fs/upload?dir=${encodeURIComponent('07_KISISEL_YEDEK_SIFRELI')}&filename=${encodeURIComponent(FAMILY_VAULT_FILENAME)}`,
        { method: 'POST', body: blob },
      );
      const j = await r.json().catch(() => null);
      if (r.ok && j?.ok) {
        setData(next);
        setDirty(false);
        setVaultExistsOnDisk(true);
        setStatusMsg(isEn ? `Saved encrypted (AES-256-GCM): ${FAMILY_VAULT_FILENAME}` : `AES-256-GCM ile şifrelendi & diske kaydedildi: ${FAMILY_VAULT_FILENAME}`);
      } else {
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = FAMILY_VAULT_FILENAME;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1500);
        setStatusMsg(isEn ? 'Encrypted & downloaded (.sgvault).' : 'Şifrelenip indirildi (.sgvault).');
      }
    } catch (e: any) {
      setStatusMsg(String(e?.message || e));
    }
    setBusy(false);
  };

  const handleLockAndWipe = () => {
    setUnlocked(false);
    setPassphrase('');
    setData(EMPTY_VAULT);
    setSelectedId('');
    setEncryptedQrValue('');
    setDirty(false);
    setStatusMsg(isEn ? 'Vault locked and wiped from RAM.' : 'Kasa kilitlendi ve hassas veriler bellekten temizlendi.');
  };

  const openMemberEditor = (m?: FamilyMember) => {
    if (m) {
      setEditId(m.id);
      setMName(m.fullName);
      setMDob(m.birthDate);
      setMBlood(m.bloodType || '0 Rh+');
      setMAllergies(m.allergies);
      setMChronic(m.chronicConditions);
      setMMeds(m.regularMeds);
      setMImm(m.immunizations);
      setMContact(m.emergencyContact);
      setMNotes(m.criticalNotes);
    } else {
      setEditId(null);
      setMName('');
      setMDob('');
      setMBlood('0 Rh+');
      setMAllergies('');
      setMChronic('');
      setMMeds('');
      setMImm('');
      setMContact('');
      setMNotes('');
    }
    setShowMemberForm(true);
  };

  const saveMemberForm = () => {
    if (!mName.trim()) return;
    const item: FamilyMember = {
      id: editId || `fam_${Date.now().toString(36)}`,
      fullName: mName.trim(),
      birthDate: mDob.trim(),
      bloodType: mBlood,
      allergies: mAllergies.trim(),
      chronicConditions: mChronic.trim(),
      regularMeds: mMeds.trim(),
      immunizations: mImm.trim(),
      emergencyContact: mContact.trim(),
      criticalNotes: mNotes.trim(),
    };
    const nextMembers = editId
      ? data.members.map((x) => (x.id === editId ? item : x))
      : [...data.members, item];
    setData((prev) => ({ ...prev, members: nextMembers }));
    setSelectedId(item.id);
    setDirty(true);
    setShowMemberForm(false);
  };

  const deleteMember = (id: string) => {
    setData((prev) => ({ ...prev, members: prev.members.filter((m) => m.id !== id) }));
    if (selectedId === id) setSelectedId('');
    setDirty(true);
  };

  const handleDownloadFhir = (m: FamilyMember) => {
    const bundle = buildFhirR4Bundle(m);
    const json = JSON.stringify(bundle, null, 2);
    const url = URL.createObjectURL(new Blob([json], { type: 'application/fhir+json' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `${m.fullName.toLowerCase().replace(/[^a-z0-9]+/g, '_') || 'patient'}.fhir.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  const handleImportQrOrText = async () => {
    const raw = importQrText.trim();
    if (!raw) return;
    try {
      if (raw.startsWith('SGV1:')) {
        if (!passphrase) {
          setStatusMsg(isEn ? 'Enter passphrase to decrypt SGV1 QR.' : 'Şifreli SGV1 QR çözmek için parolanızı girin.');
          return;
        }
        const bytes = base64ToBytes(raw.slice(5));
        const dec = await decryptVaultBlob(bytes.buffer as ArrayBuffer, passphrase);
        const m = JSON.parse(new TextDecoder().decode(dec.bytes)) as FamilyMember;
        if (m && m.fullName) {
          const cloned = { ...m, id: `fam_${Date.now().toString(36)}` };
          setData((p) => ({ ...p, members: [...p.members, cloned] }));
          setSelectedId(cloned.id);
          setDirty(true);
          setShowImportQr(false);
          setImportQrText('');
          setStatusMsg(isEn ? 'Encrypted QR member imported.' : 'Şifreli QR sağlık kimliği içe aktarıldı.');
        }
        return;
      }
      const parsed = parseCompactEmergencyQr(raw);
      if (parsed && parsed.fullName) {
        const m: FamilyMember = {
          id: `fam_${Date.now().toString(36)}`,
          fullName: parsed.fullName,
          birthDate: parsed.birthDate || '',
          bloodType: parsed.bloodType || 'Bilinmiyor',
          allergies: parsed.allergies || '',
          chronicConditions: parsed.chronicConditions || '',
          regularMeds: parsed.regularMeds || '',
          immunizations: '',
          emergencyContact: parsed.emergencyContact || '',
          criticalNotes: parsed.criticalNotes || '',
        };
        setData((p) => ({ ...p, members: [...p.members, m] }));
        setSelectedId(m.id);
        setDirty(true);
        setShowImportQr(false);
        setImportQrText('');
        setStatusMsg(isEn ? 'Offline Medical QR imported.' : 'Çevrimdışı Triyaj QR kartı eklendi.');
        return;
      }
      // Also support HL7 FHIR R4 Bundle JSON pasted directly
      const j = JSON.parse(raw);
      if (j?.resourceType === 'Bundle' && Array.isArray(j.entry)) {
        const pat = j.entry.find((e: any) => e?.resource?.resourceType === 'Patient')?.resource;
        if (pat) {
          const name = pat.name?.[0]?.text || 'FHIR Hasta';
          const bgExt = (pat.extension || []).find((x: any) => String(x.url).includes('blood-group'))?.valueString || 'Bilinmiyor';
          const cnExt = (pat.extension || []).find((x: any) => String(x.url).includes('critical-notes'))?.valueString || '';
          const alg = j.entry.filter((e: any) => e?.resource?.resourceType === 'AllergyIntolerance').map((e: any) => e.resource?.code?.text).filter(Boolean).join(', ');
          const cond = j.entry.filter((e: any) => e?.resource?.resourceType === 'Condition').map((e: any) => e.resource?.code?.text).filter(Boolean).join(', ');
          const meds = j.entry.filter((e: any) => e?.resource?.resourceType === 'MedicationStatement').map((e: any) => e.resource?.medicationCodeableConcept?.text).filter(Boolean).join(', ');
          const imm = j.entry.filter((e: any) => e?.resource?.resourceType === 'Immunization').map((e: any) => e.resource?.vaccineCode?.text).filter(Boolean).join(', ');
          const m: FamilyMember = {
            id: `fam_${Date.now().toString(36)}`,
            fullName: name,
            birthDate: pat.birthDate || '',
            bloodType: bgExt,
            allergies: alg,
            chronicConditions: cond,
            regularMeds: meds,
            immunizations: imm,
            emergencyContact: pat.telecom?.[0]?.value || '',
            criticalNotes: cnExt,
          };
          setData((p) => ({ ...p, members: [...p.members, m] }));
          setSelectedId(m.id);
          setDirty(true);
          setShowImportQr(false);
          setImportQrText('');
          setStatusMsg(isEn ? 'HL7 FHIR Bundle imported.' : 'HL7 FHIR paketi içe aktarıldı.');
        }
      }
    } catch {
      setStatusMsg(isEn ? 'Unrecognized QR / FHIR payload.' : 'Geçersiz QR veya HL7 FHIR verisi.');
    }
  };

  const addMedStock = () => {
    if (!sName.trim()) return;
    const item: MedStockItem = {
      id: `med_${Date.now().toString(36)}`,
      name: sName.trim(),
      activeIngredient: sActive.trim(),
      gtin: sGtin.trim(),
      lot: sLot.trim(),
      expiryDate: sExpiry.trim(),
      qty: sQty.trim() || '1',
      storage: sStorage,
      notes: sNotes.trim(),
    };
    setData((prev) => ({ ...prev, medStock: [item, ...prev.medStock] }));
    setDirty(true);
    setSName('');
    setSActive('');
    setSGtin('');
    setSLot('');
    setSExpiry('');
    setSQty('1 Kutu');
    setSNotes('');
  };

  const deleteMedStock = (id: string) => {
    setData((prev) => ({ ...prev, medStock: prev.medStock.filter((m) => m.id !== id) }));
    setDirty(true);
  };

  const sortedStock = useMemo(() => {
    return [...data.medStock].sort((a, b) => {
      const da = calcDaysToExpiry(a.expiryDate);
      const db = calcDaysToExpiry(b.expiryDate);
      if (da === null && db === null) return 0;
      if (da === null) return 1;
      if (db === null) return -1;
      return da - db;
    });
  }, [data.medStock]);

  const stockStats = useMemo(() => {
    let expired = 0;
    let soon = 0;
    let cold = 0;
    for (const s of data.medStock) {
      const d = calcDaysToExpiry(s.expiryDate);
      if (d !== null && d < 0) expired += 1;
      else if (d !== null && d <= 90) soon += 1;
      if (s.storage === 'cold_2_8') cold += 1;
    }
    return { expired, soon, cold };
  }, [data.medStock]);

  const activeQrStr = useMemo(() => {
    if (!selectedMember) return '';
    if (qrEncryptedMode && encryptedQrValue) return encryptedQrValue;
    return buildCompactEmergencyQr(selectedMember);
  }, [selectedMember, qrEncryptedMode, encryptedQrValue]);

  return (
    <div className="space-y-4">
      {/* Zero-Knowledge AES-256-GCM Security Control Bar */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="space-y-0.5">
            <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
              <ShieldCheck className="h-4 w-4 text-[#10b981]" />
              {isEn
                ? 'Encrypted Family Health Identity, Offline QR / HL7 FHIR & Medication Expiry Vault'
                : 'Şifreli Aile Sağlık Kimliği, Çevrimdışı QR / HL7 FHIR & İlaç SKT Takibi'}
            </div>
            <div className="text-[11px] text-[#94a3b8]">
              {isEn
                ? `Zero plaintext PII on disk: saved strictly as AES-256-GCM (PBKDF2 150k) inside 07_KISISEL_YEDEK_SIFRELI/${FAMILY_VAULT_FILENAME}.`
                : `Diskte sıfır düz metin kişisel veri: yalnızca Tarayıcı WebCrypto AES-256-GCM (PBKDF2 150 bin tur) ile 07_KISISEL_YEDEK_SIFRELI/${FAMILY_VAULT_FILENAME} dosyasına yazılır.`}
            </div>
          </div>
          {unlocked && (
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={handleSaveVault}
                className={`inline-flex items-center gap-1 rounded px-3 py-1.5 text-xs font-bold ${dirty ? 'bg-[#f59e0b] text-[#0b1120]' : 'border border-[#10b981]/50 bg-[#10b981]/15 text-[#6ee7b7]'}`}
              >
                <Lock className="h-3.5 w-3.5" />
                {dirty
                  ? (isEn ? 'Encrypt & Save (.sgvault)*' : 'Şifrele & Kaydet (.sgvault)*')
                  : (isEn ? 'Saved to Vault' : 'Kasaya Kaydedildi')}
              </button>
              <button
                type="button"
                onClick={handleLockAndWipe}
                className="inline-flex items-center gap-1 rounded border border-[#ef4444]/40 bg-[#ef4444]/10 px-3 py-1.5 text-xs font-bold text-[#fca5a5]"
              >
                <KeyRound className="h-3.5 w-3.5" />
                {isEn ? 'Lock & Wipe RAM' : 'Kilitle (Belleği Temizle)'}
              </button>
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            type="password"
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            placeholder={isEn ? 'Vault AES-256 passphrase...' : 'Kasa AES-256 parolası...'}
            className="flex-1 min-w-[220px] rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs text-[#f8fafc]"
          />
          {!unlocked && vaultExistsOnDisk && (
            <button
              type="button"
              disabled={busy}
              onClick={handleUnlockExisting}
              className="inline-flex items-center gap-1 rounded bg-[#10b981] px-4 py-1.5 text-xs font-bold text-[#0b1120]"
            >
              <Unlock className="h-3.5 w-3.5" />
              {isEn ? 'Unlock Family Vault' : 'Kasa Kilidini Aç'}
            </button>
          )}
          {!unlocked && (
            <button
              type="button"
              onClick={handleCreateNewVault}
              className="inline-flex items-center gap-1 rounded border border-[#f59e0b] bg-[#f59e0b]/15 px-3 py-1.5 text-xs font-bold text-[#fcd34d]"
            >
              <Plus className="h-3.5 w-3.5" />
              {vaultExistsOnDisk
                ? (isEn ? 'Start Blank Vault' : 'Boş Kasa Başlat')
                : (isEn ? 'Create Encrypted Vault' : 'Yeni Şifreli Kasa Oluştur')}
            </button>
          )}
          <input
            ref={fhirFileRef}
            type="file"
            accept=".json,.fhir.json,.txt"
            className="hidden"
            onChange={async (e) => {
              const f = e.target.files?.[0];
              e.target.value = '';
              if (f) {
                setImportQrText(await f.text());
                setShowImportQr(true);
              }
            }}
          />
        </div>
        {statusMsg && <div className="font-mono text-[11px] text-[#7bd0ff]">{statusMsg}</div>}
      </div>

      {unlocked && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Left: Family Members, Emergency QR Card & HL7 FHIR */}
          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="font-bold text-sm text-[#f8fafc]">
                <HeartPulse className="inline h-4 w-4 text-[#ef4444] mr-1" />
                {isEn ? `Family Medical Profiles (${data.members.length})` : `Aile Sağlık Kimlikleri (${data.members.length})`}
              </div>
              <div className="flex gap-1.5">
                <button
                  type="button"
                  onClick={() => setShowImportQr((v) => !v)}
                  className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[11px] text-[#cbd5e1]"
                >
                  <Upload className="h-3 w-3" />
                  {isEn ? 'Import QR/FHIR' : 'QR/FHIR İçe Aktar'}
                </button>
                <button
                  type="button"
                  onClick={() => openMemberEditor()}
                  className="inline-flex items-center gap-1 rounded bg-[#0284c7] px-2.5 py-1 text-[11px] font-bold text-white"
                >
                  <UserPlus className="h-3 w-3" />
                  {isEn ? 'Add Person' : 'Kişi Ekle'}
                </button>
              </div>
            </div>

            {showImportQr && (
              <div className="rounded border border-[#38bdf8]/40 bg-[#0b1120] p-3 space-y-2 text-xs">
                <div className="font-semibold text-[#7bd0ff]">
                  {isEn ? 'Paste SIGINAK:MED1 QR, SGV1:... encrypted QR, or HL7 FHIR JSON:' : 'SIGINAK:MED1 QR, SGV1:... şifreli QR veya HL7 FHIR JSON yapıştırın:'}
                </div>
                <textarea
                  rows={3}
                  value={importQrText}
                  onChange={(e) => setImportQrText(e.target.value)}
                  className="w-full rounded border border-[#334155] bg-[#111827] p-2 font-mono text-[11px] text-[#f8fafc]"
                />
                <div className="flex justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => fhirFileRef.current?.click()}
                    className="rounded border border-[#334155] px-2.5 py-1 text-[11px] text-[#cbd5e1]"
                  >
                    {isEn ? 'Select .fhir.json File' : '.fhir.json Dosyası Seç'}
                  </button>
                  <button
                    type="button"
                    onClick={handleImportQrOrText}
                    className="rounded bg-[#10b981] px-3 py-1 font-bold text-[#0b1120]"
                  >
                    {isEn ? 'Import Card' : 'Kartı İçe Aktar'}
                  </button>
                </div>
              </div>
            )}

            {showMemberForm && (
              <div className="rounded border border-[#f59e0b]/40 bg-[#0b1120] p-3 space-y-2 text-xs">
                <div className="font-bold text-[#fcd34d]">
                  {editId ? (isEn ? 'Edit Family Member' : 'Kayıt Düzenle') : (isEn ? 'New Family Member Card' : 'Yeni Aile Sağlık Kimliği')}
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  <input value={mName} onChange={(e) => setMName(e.target.value)} placeholder={isEn ? 'Full Name *' : 'Ad Soyad *'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc] sm:col-span-2" />
                  <select value={mBlood} onChange={(e) => setMBlood(e.target.value)} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]">
                    {BLOOD_TYPES.map((bt) => <option key={bt} value={bt}>{bt}</option>)}
                  </select>
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <input value={mDob} onChange={(e) => setMDob(e.target.value)} placeholder={isEn ? 'Birth Date (YYYY-MM-DD)' : 'Doğum Tarihi (YYYY-AA-GG)'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                  <input value={mContact} onChange={(e) => setMContact(e.target.value)} placeholder={isEn ? 'Emergency Contact & Tel' : 'Acil Yakını & Tel'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                </div>
                <input value={mAllergies} onChange={(e) => setMAllergies(e.target.value)} placeholder={isEn ? 'Critical Allergies (e.g. Penicillin, Latex)' : 'Kritik Alerjiler (örn. Penisilin, Lateks)'} className="w-full rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                <input value={mChronic} onChange={(e) => setMChronic(e.target.value)} placeholder={isEn ? 'Chronic Conditions (e.g. Type 1 Diabetes)' : 'Kronik Hastalıklar (örn. Tip 1 Diyabet, Astım)'} className="w-full rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                <input value={mMeds} onChange={(e) => setMMeds(e.target.value)} placeholder={isEn ? 'Regular Medications & Dose (e.g. Insulin 10U)' : 'Düzenli İlaçlar & Doz (örn. İnsülin, Coraspin)'} className="w-full rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <input value={mImm} onChange={(e) => setMImm(e.target.value)} placeholder={isEn ? 'Immunizations (e.g. Tetanus 2024)' : 'Aşılar (örn. Tetanos 2024)'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                  <input value={mNotes} onChange={(e) => setMNotes(e.target.value)} placeholder={isEn ? 'Critical Notes (pacemaker, cold chain)' : 'Kritik Not (kalp pili, insülin soğuk zincir)'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                </div>
                <div className="flex justify-end gap-2">
                  <button type="button" onClick={() => setShowMemberForm(false)} className="rounded border border-[#334155] px-3 py-1 text-[#cbd5e1]">{isEn ? 'Cancel' : 'İptal'}</button>
                  <button type="button" onClick={saveMemberForm} className="rounded bg-[#10b981] px-4 py-1 font-bold text-[#0b1120]">{isEn ? 'Apply' : 'Kayda Ekle'}</button>
                </div>
              </div>
            )}

            {/* Member Selector Pills */}
            {data.members.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {data.members.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => setSelectedId(m.id)}
                    className={`rounded-full border px-3 py-1 text-xs font-semibold ${selectedMember?.id === m.id ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
                  >
                    {m.fullName} ({m.bloodType})
                  </button>
                ))}
              </div>
            )}

            {selectedMember ? (
              <div className="rounded-lg border border-[#38bdf8]/40 bg-[#0b1120] p-4 space-y-3">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="space-y-1 text-xs flex-1 min-w-[200px]">
                    <div className="flex items-center gap-2">
                      <span className="text-base font-extrabold text-[#f8fafc]">{selectedMember.fullName}</span>
                      <span className="rounded bg-[#dc2626] px-2 py-0.5 font-mono text-xs font-bold text-white">{selectedMember.bloodType}</span>
                    </div>
                    {selectedMember.birthDate && <div className="text-[#94a3b8]">{isEn ? 'DOB' : 'Doğum'}: {selectedMember.birthDate}</div>}
                    <div className="text-[#fca5a5]"><b>{isEn ? 'Allergies' : 'Alerjiler'}:</b> {selectedMember.allergies || (isEn ? 'None recorded' : 'Belirtilmedi')}</div>
                    <div className="text-[#e2e8f0]"><b>{isEn ? 'Conditions' : 'Kronik'}:</b> {selectedMember.chronicConditions || '—'}</div>
                    <div className="text-[#7dd3fc]"><b>{isEn ? 'Regular Meds' : 'Düzenli İlaçlar'}:</b> {selectedMember.regularMeds || '—'}</div>
                    {selectedMember.immunizations && <div className="text-[#6ee7b7]"><b>{isEn ? 'Vaccines' : 'Aşılar'}:</b> {selectedMember.immunizations}</div>}
                    {selectedMember.emergencyContact && <div className="text-[#fde68a]"><b>{isEn ? 'Emergency Contact' : 'Acil Yakını'}:</b> {selectedMember.emergencyContact}</div>}
                    {selectedMember.criticalNotes && <div className="text-[#f59e0b]"><b>⚠ {isEn ? 'Critical' : 'Kritik'}:</b> {selectedMember.criticalNotes}</div>}
                  </div>
                  <div className="flex flex-col items-center gap-1.5">
                    <QrCanvas value={activeQrStr} size={156} />
                    <button
                      type="button"
                      onClick={() => setQrEncryptedMode((v) => !v)}
                      className={`rounded border px-2 py-0.5 text-[10px] font-bold ${qrEncryptedMode ? 'border-[#10b981] bg-[#10b981]/15 text-[#6ee7b7]' : 'border-[#f59e0b]/50 bg-[#f59e0b]/15 text-[#fcd34d]'}`}
                    >
                      <QrCode className="inline h-3 w-3 mr-1" />
                      {qrEncryptedMode
                        ? (isEn ? 'Mode: AES-256 Encrypted QR' : 'Mod: AES-256 Şifreli QR')
                        : (isEn ? 'Mode: Open Triage QR' : 'Mod: Açık Triyaj QR')}
                    </button>
                  </div>
                </div>

                <div className="flex flex-wrap gap-2 pt-2 border-t border-[#1e293b] text-xs">
                  <button
                    type="button"
                    onClick={() => handleDownloadFhir(selectedMember)}
                    className="inline-flex items-center gap-1 rounded border border-[#38bdf8]/40 bg-[#0284c7]/20 px-2.5 py-1 font-semibold text-[#7dd3fc]"
                  >
                    <FileJson className="h-3.5 w-3.5" />
                    {isEn ? 'Export HL7 FHIR R4' : 'HL7 FHIR R4 (.fhir.json) İndir'}
                  </button>
                  <button
                    type="button"
                    onClick={() => window.print()}
                    className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1 text-[#cbd5e1]"
                  >
                    <Printer className="h-3.5 w-3.5" />
                    {isEn ? 'Print Card' : 'Kartı Yazdır'}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPocketCardOpen((v) => !v)}
                    className="inline-flex items-center gap-1 rounded border border-[#f59e0b]/60 bg-[#f59e0b]/15 px-2.5 py-1 font-bold text-[#ffc174]"
                  >
                    <QrCode className="h-3.5 w-3.5" />
                    {isEn ? 'Wallet Disaster Card & QR Print' : 'Cüzdan Afet Kartı & QR Baskısı'}
                  </button>
                  <button
                    type="button"
                    onClick={() => openMemberEditor(selectedMember)}
                    className="rounded border border-[#334155] px-2.5 py-1 text-[#cbd5e1]"
                  >
                    {isEn ? 'Edit' : 'Düzenle'}
                  </button>
                  <button
                    type="button"
                    onClick={() => deleteMember(selectedMember.id)}
                    className="ml-auto inline-flex items-center gap-1 rounded border border-[#ef4444]/40 px-2 py-1 text-[#fca5a5]"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>

                {pocketCardOpen && (
                  <div className="print-doc-page mt-3 rounded-lg border-2 border-dashed border-[#f59e0b] bg-[#ffffff] p-4 text-[#0f172a] space-y-3">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#cbd5e1] pb-2 no-print">
                      <span className="text-xs font-bold text-[#0f172a]">
                        {isEn ? 'Printable ISO Pocket Emergency Card (Battery-Free)' : 'Cüzdan Boyutu Aile Afet Kartı (Şarj Bitse Bile Cepte Taşınır)'}
                      </span>
                      <div className="flex items-center gap-2">
                        <input
                          value={rallyPoint}
                          onChange={(e) => {
                            setRallyPoint(e.target.value);
                            localStorage.setItem('siginak_rally_point', e.target.value);
                          }}
                          placeholder="Buluşma Noktası"
                          className="rounded border border-[#94a3b8] bg-white px-2 py-1 text-[11px] text-[#0f172a]"
                        />
                        <button
                          type="button"
                          onClick={() => {
                            if (!cardPinLocked) {
                              setCardPinLocked(true);
                              setCardPinInput('');
                            } else if (cardPinInput === (passphrase || '1234').slice(0, 8) || cardPinInput === '0000') {
                              setCardPinLocked(false);
                            }
                          }}
                          className="rounded bg-[#0f172a] px-2.5 py-1 text-[11px] font-bold text-white"
                        >
                          <Lock className="inline h-3 w-3 mr-1" />{cardPinLocked ? (isEn ? 'Unlock' : 'Kilidi Aç') : (isEn ? 'Hide Screen Details' : 'Ekranda Gizle/Kilitle')}
                        </button>
                        <button type="button" onClick={() => window.print()} className="rounded bg-[#f59e0b] px-3 py-1 text-[11px] font-bold text-[#0f172a]">
                          <Printer className="inline h-3 w-3 mr-1" />PDF / Yazdır
                        </button>
                      </div>
                    </div>
                    {cardPinLocked ? (
                      <div className="rounded border border-[#cbd5e1] bg-[#f8fafc] p-4 text-center space-y-2 no-print">
                        <div className="text-xs font-bold">{isEn ? 'Screen Card Locked — Enter Vault Passphrase (or 0000)' : 'Ekran Gizlilik Kilidi Açık — Parola (veya 0000) Girin'}</div>
                        <input type="password" value={cardPinInput} onChange={(e) => setCardPinInput(e.target.value)} placeholder="PIN / Parola" className="rounded border border-[#94a3b8] px-3 py-1 text-xs" />
                      </div>
                    ) : (
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <div className="rounded-lg border-2 border-[#0f172a] p-3 space-y-1 text-[11px]">
                          <div className="flex items-center justify-between border-b border-[#0f172a] pb-1">
                            <span className="font-black uppercase">🚨 AİLE AFET KARTI</span>
                            <span className="rounded bg-[#dc2626] px-1.5 py-0.5 font-mono font-bold text-white">{selectedMember.bloodType}</span>
                          </div>
                          <div><b>Ad Soyad:</b> {selectedMember.fullName} {selectedMember.birthDate ? `(${selectedMember.birthDate})` : ''}</div>
                          <div className="text-[#b91c1c]"><b>ALERJİ:</b> {selectedMember.allergies || 'Yok'}</div>
                          <div><b>İLAÇLAR:</b> {selectedMember.regularMeds || 'Yok'}</div>
                          <div><b>BULUŞMA NOKTASI:</b> {rallyPoint}</div>
                          <div><b>ACİL İRTİBAT:</b> {selectedMember.emergencyContact || '—'}</div>
                        </div>
                        <div className="rounded-lg border-2 border-[#0f172a] p-3 flex items-center justify-between gap-2 text-[10px]">
                          <div className="space-y-1">
                            <div className="font-black">QR ACİL KİMLİK</div>
                            <div><b>Kronik:</b> {selectedMember.chronicConditions || '—'}</div>
                            <div><b>Aşılar:</b> {selectedMember.immunizations || '—'}</div>
                            <div className="text-[#b45309]"><b>Not:</b> {selectedMember.criticalNotes || 'Telefon şarjı bitse de geçerlidir'}</div>
                          </div>
                          <QrCanvas value={`${activeQrStr}|RALLY:${rallyPoint}`} size={102} />
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            ) : (
              <div className="rounded border border-dashed border-[#334155] p-6 text-center text-xs text-[#94a3b8]">
                {isEn
                  ? 'No family health profiles added yet. Click "Add Person" to build an offline QR + HL7 FHIR emergency card.'
                  : 'Henüz aile sağlık kimliği eklenmedi. Çevrimdışı QR + HL7 FHIR acil sağlık kartı oluşturmak için "Kişi Ekle"ye tıklayın.'}
              </div>
            )}
          </div>

          {/* Right: Medication Expiry (SKT) & Cold-Chain Stock Tracker */}
          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="font-bold text-sm text-[#f8fafc]">
                {isEn ? `Medication Stock & Expiry (SKT) Tracker (${data.medStock.length})` : `İlaç Stoğu & SKT / Soğuk Zincir Takibi (${data.medStock.length})`}
              </div>
              <div className="flex gap-1.5 text-[10px] font-mono">
                <span className={`rounded px-2 py-0.5 font-bold ${stockStats.expired > 0 ? 'bg-[#ef4444] text-white' : 'bg-[#1e293b] text-[#94a3b8]'}`}>
                  {isEn ? `Expired: ${stockStats.expired}` : `SKT Geçmiş: ${stockStats.expired}`}
                </span>
                <span className={`rounded px-2 py-0.5 font-bold ${stockStats.soon > 0 ? 'bg-[#f59e0b] text-[#0b1120]' : 'bg-[#1e293b] text-[#94a3b8]'}`}>
                  {isEn ? `<=90d: ${stockStats.soon}` : `<=90 Gün: ${stockStats.soon}`}
                </span>
                <span className="rounded bg-[#0284c7]/25 px-2 py-0.5 font-bold text-[#7dd3fc]">
                  ❄ {stockStats.cold}
                </span>
              </div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 text-xs">
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <input value={sName} onChange={(e) => setSName(e.target.value)} placeholder={isEn ? 'Medication name *' : 'İlaç adı * (örn. Augmentin 1g)'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                <input value={sActive} onChange={(e) => setSActive(e.target.value)} placeholder={isEn ? 'Active ingredient' : 'Etken madde (örn. Amoksisilin)'} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
              </div>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                <input value={sExpiry} onChange={(e) => setSExpiry(e.target.value)} placeholder="SKT YYYY-MM-DD" className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 font-mono text-[#f8fafc]" />
                <input value={sQty} onChange={(e) => setSQty(e.target.value)} placeholder={isEn ? 'Qty (2 boxes)' : 'Miktar (2 Kutu)'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 text-[#f8fafc]" />
                <input value={sGtin} onChange={(e) => setSGtin(e.target.value)} placeholder="GTIN / Barkod" className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 font-mono text-[#f8fafc]" />
                <input value={sLot} onChange={(e) => setSLot(e.target.value)} placeholder={isEn ? 'Lot #' : 'Parti No'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1.5 font-mono text-[#f8fafc]" />
              </div>
              <div className="flex flex-wrap gap-2">
                <select value={sStorage} onChange={(e) => setSStorage(e.target.value as any)} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#cbd5e1]">
                  <option value="room">{isEn ? 'Room Temp (15-25°C)' : 'Oda Sıcaklığı (15–25°C)'}</option>
                  <option value="cold_2_8">{isEn ? 'Cold Chain (2-8°C)' : '❄ Soğuk Zincir (2–8°C)'}</option>
                  <option value="dark_dry">{isEn ? 'Dark & Dry' : 'Kuru & Karanlık'}</option>
                </select>
                <input value={sNotes} onChange={(e) => setSNotes(e.target.value)} placeholder={isEn ? 'Notes (assigned member...)' : 'Not (kime ait / doz)...'} className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 text-[#f8fafc]" />
                <button type="button" onClick={addMedStock} className="inline-flex items-center gap-1 rounded bg-[#10b981] px-3 py-1.5 font-bold text-[#0b1120]">
                  <Plus className="h-3.5 w-3.5" />
                  {isEn ? 'Add Stock' : 'Stoğa Ekle'}
                </button>
              </div>
            </div>

            <div className="max-h-[340px] overflow-y-auto space-y-2">
              {sortedStock.map((item) => {
                const days = calcDaysToExpiry(item.expiryDate);
                const expired = days !== null && days < 0;
                const soon = days !== null && days >= 0 && days <= 90;
                return (
                  <div
                    key={item.id}
                    className={`rounded border p-2.5 text-xs flex items-center justify-between gap-2 ${
                      expired
                        ? 'border-[#ef4444]/60 bg-[#450a0a]/30'
                        : soon
                          ? 'border-[#f59e0b]/50 bg-[#78350f]/20'
                          : 'border-[#1e293b] bg-[#0b1120]'
                    }`}
                  >
                    <div className="space-y-0.5 min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-bold text-[#f8fafc]">{item.name}</span>
                        <span className="rounded bg-[#1e293b] px-1.5 py-0.5 text-[10px] text-[#cbd5e1]">{item.qty}</span>
                        {item.storage === 'cold_2_8' && (
                          <span className="inline-flex items-center gap-0.5 rounded bg-[#0284c7]/30 px-1.5 py-0.5 text-[10px] text-[#7dd3fc]">
                            <Snowflake className="h-2.5 w-2.5" /> 2–8°C
                          </span>
                        )}
                      </div>
                      <div className="text-[11px] text-[#94a3b8]">
                        {item.activeIngredient && <span>{item.activeIngredient} • </span>}
                        {item.gtin && <span className="font-mono">GTIN:{item.gtin} </span>}
                        {item.lot && <span className="font-mono">LOT:{item.lot} </span>}
                        {item.notes && <span>• {item.notes}</span>}
                      </div>
                    </div>
                    <div className="flex items-center gap-2 shrink-0">
                      <div className="text-right font-mono">
                        <div className={`font-bold ${expired ? 'text-[#f87171]' : soon ? 'text-[#fbbf24]' : 'text-[#56e5a9]'}`}>
                          {item.expiryDate || '—'}
                        </div>
                        {days !== null && (
                          <div className="text-[10px] text-[#94a3b8]">
                            {expired
                              ? (isEn ? `${Math.abs(days)}d EXPIRED` : `${Math.abs(days)}g GEÇMİŞ`)
                              : (isEn ? `${days}d left` : `${days} gün`)}
                          </div>
                        )}
                      </div>
                      <button type="button" onClick={() => deleteMedStock(item.id)} className="text-[#94a3b8] hover:text-[#ef4444]">
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
              {sortedStock.length === 0 && (
                <div className="rounded border border-dashed border-[#334155] p-5 text-center text-xs text-[#94a3b8]">
                  {isEn
                    ? 'Track family/shelter medications & expiry dates manually above or via Tab 5 GS1 2D Barcode Scanner.'
                    : 'Aile veya sığınak ilaçlarını yukarıdan ekleyin ya da 5. Sekmede okuttuğunuz İTS/GS1 karekoduyla doğrudan buraya aktarın.'}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
