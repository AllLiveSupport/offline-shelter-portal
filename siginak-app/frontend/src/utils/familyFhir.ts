export interface FamilyMember {
  id: string;
  fullName: string;
  birthDate: string;
  bloodType: string;
  allergies: string;
  chronicConditions: string;
  regularMeds: string;
  immunizations: string;
  emergencyContact: string;
  criticalNotes: string;
}

export interface MedStockItem {
  id: string;
  name: string;
  activeIngredient: string;
  gtin: string;
  lot: string;
  expiryDate: string; // YYYY-MM-DD or YYYY-MM
  qty: string;
  storage: 'room' | 'cold_2_8' | 'dark_dry';
  notes: string;
}

export interface FamilyHealthVaultData {
  version: number;
  updatedAt: string;
  members: FamilyMember[];
  medStock: MedStockItem[];
}

export const FAMILY_VAULT_FILENAME = 'family_health_vault.sgvault';

export const BLOOD_TYPES = [
  '0 Rh+', '0 Rh-', 'A Rh+', 'A Rh-', 'B Rh+', 'B Rh-', 'AB Rh+', 'AB Rh-', 'Bilinmiyor',
];

export function calcDaysToExpiry(expiryStr: string): number | null {
  const s = (expiryStr || '').trim();
  if (!s) return null;
  let norm = s;
  if (/^\d{4}-\d{2}$/.test(s)) {
    const [y, m] = s.split('-').map(Number);
    const lastDay = new Date(y, m, 0).getDate();
    norm = `${s}-${String(lastDay).padStart(2, '0')}`;
  }
  const dt = new Date(`${norm}T23:59:59`);
  if (Number.isNaN(dt.getTime())) return null;
  const now = new Date();
  return Math.ceil((dt.getTime() - now.getTime()) / (24 * 3600 * 1000));
}

export function buildFhirR4Bundle(m: FamilyMember) {
  const patientId = `pat-${m.id}`;
  const splitList = (raw: string) =>
    raw
      .split(/[,;\n]+/)
      .map((x) => x.trim())
      .filter(Boolean);

  const entries: any[] = [
    {
      fullUrl: `urn:uuid:${patientId}`,
      resource: {
        resourceType: 'Patient',
        id: patientId,
        name: [{ use: 'official', text: m.fullName }],
        birthDate: m.birthDate || undefined,
        telecom: m.emergencyContact
          ? [{ system: 'phone', value: m.emergencyContact, use: 'mobile' }]
          : undefined,
        extension: [
          {
            url: 'https://siginak.local/fhir/StructureDefinition/blood-group',
            valueString: m.bloodType || 'Bilinmiyor',
          },
          ...(m.criticalNotes
            ? [{ url: 'https://siginak.local/fhir/StructureDefinition/critical-notes', valueString: m.criticalNotes }]
            : []),
        ],
      },
    },
  ];

  splitList(m.allergies).forEach((al, idx) => {
    entries.push({
      fullUrl: `urn:uuid:alg-${m.id}-${idx}`,
      resource: {
        resourceType: 'AllergyIntolerance',
        id: `alg-${m.id}-${idx}`,
        clinicalStatus: { coding: [{ system: 'http://terminology.hl7.org/CodeSystem/allergyintolerance-clinical', code: 'active' }] },
        criticality: 'high',
        code: { text: al },
        patient: { reference: `urn:uuid:${patientId}` },
      },
    });
  });

  splitList(m.chronicConditions).forEach((cond, idx) => {
    entries.push({
      fullUrl: `urn:uuid:cond-${m.id}-${idx}`,
      resource: {
        resourceType: 'Condition',
        id: `cond-${m.id}-${idx}`,
        clinicalStatus: { coding: [{ system: 'http://terminology.hl7.org/CodeSystem/condition-clinical', code: 'active' }] },
        code: { text: cond },
        subject: { reference: `urn:uuid:${patientId}` },
      },
    });
  });

  splitList(m.regularMeds).forEach((med, idx) => {
    entries.push({
      fullUrl: `urn:uuid:med-${m.id}-${idx}`,
      resource: {
        resourceType: 'MedicationStatement',
        id: `med-${m.id}-${idx}`,
        status: 'active',
        medicationCodeableConcept: { text: med },
        subject: { reference: `urn:uuid:${patientId}` },
      },
    });
  });

  splitList(m.immunizations).forEach((imm, idx) => {
    entries.push({
      fullUrl: `urn:uuid:imm-${m.id}-${idx}`,
      resource: {
        resourceType: 'Immunization',
        id: `imm-${m.id}-${idx}`,
        status: 'completed',
        vaccineCode: { text: imm },
        patient: { reference: `urn:uuid:${patientId}` },
      },
    });
  });

  return {
    resourceType: 'Bundle',
    id: `siginak-fhir-${m.id}`,
    type: 'document',
    timestamp: new Date().toISOString(),
    meta: {
      profile: ['http://hl7.org/fhir/StructureDefinition/Bundle'],
      tag: [{ system: 'https://siginak.local', code: 'offline-emergency-health-card' }],
    },
    entry: entries,
  };
}

export function buildCompactEmergencyQr(m: FamilyMember): string {
  const clean = (s: string, maxLen: number) =>
    (s || '').replace(/[\r\n|]+/g, ', ').trim().slice(0, maxLen);
  const parts = [
    'SIGINAK:MED1',
    `N:${clean(m.fullName, 44)}`,
    `D:${clean(m.birthDate, 12)}`,
    `B:${clean(m.bloodType, 12)}`,
    `A:${clean(m.allergies || 'YOK', 70)}`,
    `C:${clean(m.chronicConditions || 'YOK', 60)}`,
    `M:${clean(m.regularMeds || 'YOK', 70)}`,
    `K:${clean(m.emergencyContact, 45)}`,
  ];
  if (m.criticalNotes) parts.push(`X:${clean(m.criticalNotes, 55)}`);
  return parts.join('|');
}

export function parseCompactEmergencyQr(raw: string): Partial<FamilyMember> | null {
  const s = (raw || '').trim();
  if (!s.startsWith('SIGINAK:MED1|')) return null;
  const out: Partial<FamilyMember> = {};
  for (const tok of s.split('|').slice(1)) {
    const idx = tok.indexOf(':');
    if (idx <= 0) continue;
    const k = tok.slice(0, idx);
    const v = tok.slice(idx + 1).trim();
    if (k === 'N') out.fullName = v;
    else if (k === 'D') out.birthDate = v;
    else if (k === 'B') out.bloodType = v;
    else if (k === 'A') out.allergies = v === 'YOK' ? '' : v;
    else if (k === 'C') out.chronicConditions = v === 'YOK' ? '' : v;
    else if (k === 'M') out.regularMeds = v === 'YOK' ? '' : v;
    else if (k === 'K') out.emergencyContact = v;
    else if (k === 'X') out.criticalNotes = v;
  }
  return out;
}

