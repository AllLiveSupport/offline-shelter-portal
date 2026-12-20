/**
 * Pure-TS offline GS1 DataMatrix (Türkiye İTS 2D Karekod) & EAN-13 / UPC barcode parser.
 * Zero network calls, deterministic parsing of AI (01) GTIN, (17) Expiry YYMMDD,
 * (10) Batch/Lot, and (21) Serial Number in both parenthesized and raw FNC1 streams.
 */

export type ExpiryStatus = 'ok' | 'expiring_soon' | 'expired' | 'unknown';

export interface ParsedBarcode {
  raw: string;
  format: string;
  isGs1: boolean;
  gtin14: string;
  ean13: string;
  expiryRaw: string;
  expiryIso: string | null;
  expiryStatus: ExpiryStatus;
  daysUntilExpiry: number | null;
  lot: string;
  serial: string;
  otherAis: Record<string, string>;
}

const GS = '\u001d';
const SYMBOLOGY_PREFIX_RE = /^\](?:d2|C1|e0|E0|Q3|J1)/;

function formatGs1Date(yymmdd: string, now = new Date()): {
  iso: string | null;
  status: ExpiryStatus;
  days: number | null;
} {
  if (!/^\d{6}$/.test(yymmdd)) {
    return { iso: null, status: 'unknown', days: null };
  }
  const yy = Number(yymmdd.slice(0, 2));
  const mm = Number(yymmdd.slice(2, 4));
  let dd = Number(yymmdd.slice(4, 6));
  if (mm < 1 || mm > 12 || dd > 31) {
    return { iso: null, status: 'unknown', days: null };
  }
  // GS1 standard: pivot century at +50/-50 around 2000-2099 for medical shelf-life
  const year = yy >= 80 ? 1900 + yy : 2000 + yy;
  // GS1 rule: DD === 00 represents the last day of that month
  if (dd === 0) {
    dd = new Date(Date.UTC(year, mm, 0)).getUTCDate();
  }
  const expUtc = Date.UTC(year, mm - 1, dd);
  const chk = new Date(expUtc);
  if (chk.getUTCFullYear() !== year || chk.getUTCMonth() !== mm - 1 || chk.getUTCDate() !== dd) {
    return { iso: null, status: 'unknown', days: null };
  }
  const iso = `${String(year).padStart(4, '0')}-${String(mm).padStart(2, '0')}-${String(dd).padStart(2, '0')}`;
  const todayUtc = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
  const days = Math.floor((expUtc - todayUtc) / 86_400_000);
  const status: ExpiryStatus = days < 0 ? 'expired' : days <= 90 ? 'expiring_soon' : 'ok';
  return { iso, status, days };
}

function parseParenthesizedGs1(text: string): Record<string, string> | null {
  if (!text.includes('(01)')) return null;
  const map: Record<string, string> = {};
  const re = /\((\d{2,4})\)([^()]*)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    map[m[1]] = m[2].replace(/\u001d/g, '').trim();
  }
  return Object.keys(map).length > 0 ? map : null;
}

/**
 * Parse raw FNC1/GS-delimited GS1 stream sequentially using standard AI lengths:
 * fixed: 01(14), 11(6), 13(6), 15(6), 17(6)
 * variable (terminated by GS \x1D or end-of-string): 10, 21, 30, 240, 710..
 */
function parseRawGs1Stream(input: string): Record<string, string> {
  const ais: Record<string, string> = {};
  let idx = 0;
  const FIXED_2: Record<string, number> = {
    '01': 14,
    '02': 14,
    '11': 6,
    '12': 6,
    '13': 6,
    '15': 6,
    '16': 6,
    '17': 6,
  };
  while (idx < input.length) {
    if (input[idx] === GS) {
      idx++;
      continue;
    }
    const ai2 = input.slice(idx, idx + 2);
    if (ai2 in FIXED_2) {
      const len = FIXED_2[ai2];
      const val = input.slice(idx + 2, idx + 2 + len);
      if (val.length === len) {
        ais[ai2] = val;
        idx += 2 + len;
        continue;
      }
      break;
    }
    if (ai2 === '10' || ai2 === '21') {
      const gsPos = input.indexOf(GS, idx + 2);
      // Turkish ITS tolerance: some older scanners omit GS before 17YYMMDD inside AI 21 if lot follows
      const tail = gsPos >= 0 ? input.slice(idx + 2, gsPos) : input.slice(idx + 2);
      if (gsPos < 0 && ai2 === '21' && !('17' in ais)) {
        const embedded17 = tail.match(/^([A-Za-z0-9._/-]{1,20}?)17(\d{6})10([A-Za-z0-9._/-]{1,20})$/);
        if (embedded17) {
          ais['21'] = embedded17[1];
          ais['17'] = embedded17[2];
          ais['10'] = embedded17[3];
          break;
        }
      }
      ais[ai2] = tail;
      idx = gsPos >= 0 ? gsPos + 1 : input.length;
      continue;
    }
    // Generic 2- or 3-digit variable AI delimited by GS
    const gsPos = input.indexOf(GS, idx + 2);
    if (ai2.length === 2 && /^\d{2}$/.test(ai2)) {
      ais[ai2] = gsPos >= 0 ? input.slice(idx + 2, gsPos) : input.slice(idx + 2);
      idx = gsPos >= 0 ? gsPos + 1 : input.length;
    } else {
      break;
    }
  }
  return ais;
}

export function normalizeGtin14(digits: string): { gtin14: string; ean13: string } {
  const clean = digits.replace(/\D/g, '');
  if (!clean || clean.length < 8 || clean.length > 14) {
    return { gtin14: '', ean13: '' };
  }
  const gtin14 = clean.padStart(14, '0');
  const ean13 = gtin14.startsWith('0') ? gtin14.slice(1) : gtin14;
  return { gtin14, ean13 };
}

export function parseGs1Barcode(rawInput: string, format = '', now = new Date()): ParsedBarcode {
  const cleaned = (rawInput || '')
    .replace(SYMBOLOGY_PREFIX_RE, '')
    .replace(/<GS>|<FNC1>/gi, GS)
    .trim();
  const paren = parseParenthesizedGs1(cleaned);
  let ais: Record<string, string> = {};
  let isGs1 = false;

  if (paren && paren['01']) {
    ais = paren;
    isGs1 = true;
  } else if (cleaned.startsWith('01') && /^01\d{14}/.test(cleaned)) {
    ais = parseRawGs1Stream(cleaned);
    isGs1 = Boolean(ais['01']);
  }

  if (isGs1 && ais['01']) {
    const { gtin14, ean13 } = normalizeGtin14(ais['01']);
    const expRaw = ais['17'] || '';
    const { iso, status, days } = formatGs1Date(expRaw, now);
    const otherAis: Record<string, string> = {};
    for (const [k, v] of Object.entries(ais)) {
      if (!['01', '10', '17', '21'].includes(k)) {
        otherAis[k] = v;
      }
    }
    return {
      raw: rawInput,
      format: format || 'DataMatrix (GS1 İTS)',
      isGs1: true,
      gtin14,
      ean13,
      expiryRaw: expRaw,
      expiryIso: iso,
      expiryStatus: status,
      daysUntilExpiry: days,
      lot: ais['10'] || '',
      serial: ais['21'] || '',
      otherAis,
    };
  }

  // Fallback linear EAN-13 / EAN-8 / UPC-A / Code128
  const digitsOnly = cleaned.replace(/\D/g, '');
  const { gtin14, ean13 } = normalizeGtin14(digitsOnly);
  return {
    raw: rawInput,
    format: format || (ean13.length === 13 ? 'EAN-13' : 'Barcode'),
    isGs1: false,
    gtin14,
    ean13,
    expiryRaw: '',
    expiryIso: null,
    expiryStatus: 'unknown',
    daysUntilExpiry: null,
    lot: '',
    serial: '',
    otherAis: {},
  };
}
