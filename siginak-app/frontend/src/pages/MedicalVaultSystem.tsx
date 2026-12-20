import { useEffect, useRef, useState } from 'react';
import {
  Activity, AlertTriangle, BookOpen, Calculator, Camera, Droplets, ExternalLink,
  Flame, HeartPulse, KeyRound, Leaf, Lock, Plus, Radio, Radiation, ScanBarcode, Send, ShieldAlert,
  ShieldCheck, Stethoscope, Trash2, Unlock, Upload, Volume2, VolumeX, X
} from 'lucide-react';
import { useLang } from '../i18n';
import { OfflineVoiceMic } from '../components/OfflineVoiceMic';
import { OfflineTtsButton } from '../components/OfflineTtsButton';
import { PillFinderPanel } from '../components/PillFinderPanel';
import { FloraFungiPanel } from '../components/FloraFungiPanel';
import { FamilyHealthVault, StockDraft } from '../components/FamilyHealthVault';
import { MorseAndCelestialPanel } from '../components/MorseAndCelestialPanel';
import { compressImageToDataUrl } from '../utils/imageUtils';
import { decryptVaultBlob, encryptVaultBlob } from '../utils/sgvault';
import type { SystemSnapshot } from '../types';

export type MedTab = 'triage' | 'calc_proto' | 'nomad' | 'vault_sos' | 'pills_barcode' | 'flora_fungi' | 'family_vault';
type TriageCode = 'KIRMIZI' | 'SARI' | 'YESIL' | 'SIYAH';

interface TriageCase {
  id: string;
  tag: string;
  code: TriageCode;
  note: string;
  ts: string;
}

interface ProtoItem {
  title: string;
  titleEn: string;
  tag: string;
  tagEn: string;
  steps: string[];
  stepsEn: string[];
}

const PROTOCOLS: ProtoItem[] = [
  {
    title: 'Ağır Arteriyel Kanama & Turnike',
    titleEn: 'Severe Arterial Bleeding & Tourniquet',
    tag: 'KRİTİK',
    tagEn: 'CRITICAL',
    steps: [
      'Önce yara üzerine temiz bezle 5–10 dk doğrudan ve kesintisiz güçlü baskı uygulayın.',
      'Uzuvda durmayan fışkırır tarzda kanama varsa yaranın 5–7 cm yukarısına (eklem üstüne DEĞİL) turnike sarın.',
      'Kanama durana kadar sıkın; üzerine uygulama saatini (örn. 14:25) kalıcı kalemle yazın ve asla gevşetmeyin.',
      'Yaralıyı sırtüstü yatırıp bacakları 20–30 cm yükseltin (şok pozisyonu), üzerini sıcak tutun.',
    ],
    stepsEn: [
      'Apply firm, continuous direct pressure over the wound with a clean cloth for 5–10 minutes.',
      'For unstoppable spurting limb bleeding, apply a tourniquet 5–7 cm above the wound (NEVER over a joint).',
      'Tighten until bleeding stops; write the application time (e.g., 14:25) with permanent ink and do not loosen.',
      'Lay casualty flat, elevate legs 20–30 cm (shock position), and keep them warm.',
    ],
  },
  {
    title: 'Göğüs Yaralanması (Açık Pnömotoraks)',
    titleEn: 'Open Chest Wound (Pneumothorax)',
    tag: 'ACİL',
    tagEn: 'URGENT',
    steps: [
      'Göğüste hava emen/fokurdayan delik varsa yarayı derhal temiz plastik poşet veya alüminyum folyo ile kapatın.',
      'Bandajın 3 kenarını bantla sıkıca yapıştırın, 4. alt kenarı açık bırakın (tek yönlü valf etkisi; nefes verirken hava çıkışı sağlar).',
      'Nefes darlığı hızla artarsa bandajı bir anlığına aralayıp basıncı boşaltın ve tekrar kapatın.',
    ],
    stepsEn: [
      'If a chest wound bubbles or sucks air, seal immediately with clean plastic sheeting or foil.',
      'Tape down 3 edges tightly, leaving the bottom 4th edge untaped as a one-way flutter valve on exhalation.',
      'If breathing worsens rapidly, briefly lift the seal to burp trapped air, then reseal.',
    ],
  },
  {
    title: 'Kırık & Çıkık Sabitleme (Atel)',
    titleEn: 'Fracture & Dislocation Splinting',
    tag: 'TRAVMA',
    tagEn: 'TRAUMA',
    steps: [
      'Kırık kemik ucunu asla yerine itmeye çalışmayın; açık kırık varsa üzerini steril gazlı bezle örtün.',
      'Kırığın hem altındaki hem üstündeki iki komşu eklemi birden kapsayacak sert materyalle (tahta, kalın karton, katlı gazete) sabitleyin.',
      'Bağlamadan sonra el/ayak parmaklarında morarma, soğuma veya uyuşma olup olmadığını 15 dakikada bir kontrol edin.',
    ],
    stepsEn: [
      'Never push protruding bone ends back in; cover open fractures loosely with sterile gauze.',
      'Immobilize both the joint above and the joint below the fracture using rigid splints (wood, cardboard, folded newsprint).',
      'Check fingers/toes every 15 minutes for cyanosis, coldness, or numbness after bandaging.',
    ],
  },
  {
    title: 'Şiddetli Hipotermi (Donma / Vücut Isı Kaybı)',
    titleEn: 'Severe Hypothermia & Frostbite',
    tag: 'SOĞUK',
    tagEn: 'COLD',
    steps: [
      'Islak giysileri kesin ve çıkarın; kişiyi rüzgarsız/kuru zemine alıp altına izolasyon serin.',
      'Boyun, koltuk altı ve kasık bölgelerine ılık (yakmayan) su torbası yerleştirin; sıcaklığı yavaş artırın.',
      'Donmuş el/ayak parmaklarını asla ovmayın veya sıcak sobaya doğrudan yaklaştırmayın (doku nekrozu yapar).',
    ],
    stepsEn: [
      'Cut away wet clothing carefully; shelter from wind and place insulation beneath the body.',
      'Place warm (not hot) water bottles at the neck, armpits, and groin for gradual core rewarming.',
      'Never rub frostbitten digits or place them close to open flames/stoves (causes deep tissue necrosis).',
    ],
  },
  {
    title: 'KBRN / Radyasyon Dekontaminasyon',
    titleEn: 'CBRN / Fallout Decontamination',
    tag: 'KBRN',
    tagEn: 'CBRN',
    steps: [
      'Rüzgarın geldiği yöne dik ve yukarı doğru olay alanından uzaklaşın; ağız/burnu ıslak bezle kapatın.',
      'Kontamine dış kıyafetleri baş üzerinden değil keserek çıkarıp ağzı bağlı poşete koyun (kirlenmenin %85–90’ı giderilir).',
      'Vücudu bol sabunlu ılık suyla yıkayın; saç kremi KULLANMAYIN (partikülleri saça sabitler).',
    ],
    stepsEn: [
      'Move crosswind and uphill away from the release; cover mouth and nose with a damp cloth.',
      'Cut off outer clothes instead of pulling over the head and seal in bags (removes 85–90% of contamination).',
      'Wash skin thoroughly with soap and lukewarm water; DO NOT use hair conditioner (binds radioactive particles).',
    ],
  },
  {
    title: 'İshal, Kusma & Sıvı Kaybı (Kolera/Gıda)',
    titleEn: 'Acute Diarrhea & Dehydration (ORS)',
    tag: 'SALGIN',
    tagEn: 'OUTBREAK',
    steps: [
      'Temiz 1 Litre kaynamış veya klorlanmış suya 6 silme çay kaşığı şeker + 1/2 silme çay kaşığı sofra tuzu karıştırın (WHO ORS).',
      'Yetişkinde her sulu dışkı sonrası 200–400 ml yudum yudum içirin; kusma olursa 10 dk bekleyip kaşıkla devam edin.',
      'Sütü veya şekerli gazozları asla sıvı yerine kullanmayın; dışkı alanını kireç/çamaşır suyuyla izole edin.',
    ],
    stepsEn: [
      'Mix 6 level tsp sugar + 1/2 level tsp salt into 1 Liter clean boiled/chlorinated water (WHO ORS).',
      'Give adults 200–400 ml in small sips after each loose stool; if vomiting occurs, wait 10 min and resume by spoon.',
      'Never substitute milk or soda; isolate waste latrine areas with lime or bleach.',
    ],
  },
  {
    title: 'Yanık & İnhalasyon Müdahalesi',
    titleEn: 'Burns & Inhalation Injury',
    tag: 'YANIK',
    tagEn: 'BURNS',
    steps: [
      'Yanan bölgeyi 15–20 dk temiz akan serin suyla soğutun (buz veya diş macunu/yoğurt ASLA sürmeyin).',
      'Su kabarcıklarını patlatmayın; yapışmayan temiz nemli bez veya streç filmle gevşek sarın.',
      'Yüz/kaş yanığı veya isli öksürük varsa solunum yolu şişmesi açısından ACİL öncelik verin.',
    ],
    stepsEn: [
      'Cool burned skin with clean running cool water for 15–20 min (NEVER apply ice, toothpaste, or butter).',
      'Do not pop blisters; cover loosely with clean cling wrap or non-adherent moist sterile cloth.',
      'Facial/eyebrow burns or soot-stained cough indicate airway edema — treat as CRITICAL priority.',
    ],
  },
  {
    title: 'Zorunlu Saha Doğumu Temel Adımları',
    titleEn: 'Emergency Field Childbirth Steps',
    tag: 'DOĞUM',
    tagEn: 'OBSTETRIC',
    steps: [
      'Anneyi temiz/kuru zeminde yarı oturur veya sol yan pozisyona alın; elleri sabun veya alkolle sterilize edin.',
      'Bebek doğduğunda ağzı/burnu temiz bezle silin, kurulayıp annenin göğsüne ten-tene koyun ve başını örtün.',
      'Göbek kordonunu bebekten 4 ve 6 parmak öteden temiz iki iple sıkıca bağlayıp kaynatılmış temiz bıçakla ortadan kesin; plasentayı çekmeyin.',
    ],
    stepsEn: [
      'Position mother semi-reclined or left-lateral on clean dry sheeting; scrub hands thoroughly with soap/alcohol.',
      'Upon delivery, gently wipe infant mouth/nose, dry thoroughly, place skin-to-skin on mother’s chest, and cover head.',
      'Tie umbilical cord tightly at 4 and 6 finger-widths from baby with sterile ties and cut between using boiled clean blade; never pull placenta.',
    ],
  },
  {
    title: 'Mantar, Bitki & Toksik Madde Zehirlenmesi Acil Müdahale',
    titleEn: 'Mushroom, Plant & Toxic Ingestion Emergency Protocol',
    tag: 'ZEHİR / KOMA',
    tagEn: 'POISON / COMA',
    steps: [
      'Kusma/kustuysa mantar/bitki örneğini, yemeğin artığını veya kusmuğu temiz bir poşette MUTLAKA saklayın (tür ve toksin tayini için hayati önem taşır).',
      'Bilinç bulanıklığı, nöbet veya yakıcı kimyasal şüphesinde hastayı ZORLA KUSTURMAYIN; solunum yolunu korumak için sol yan (koma/iyileşme) pozisyonuna alın.',
      'Amatoksin (Amanita phalloides/Galerina) şüphesinde 6–24 saat sonra belirtiler hafiflese bile karaciğer hasarı devam eder; agresif damar/oral sıvı (WHO ORS) ve ilk fırsatta hastane toksikolojisi gerekir.',
    ],
    stepsEn: [
      'ALWAYS save remaining mushroom/plant fragments, food leftovers, or vomitus in a clean bag for hospital toxicology identification.',
      'Do NOT force vomiting in drowsy, seizing, or caustic ingestions; place patient in left-lateral recovery position to protect airway.',
      'With suspected Amanita/Galerina poisoning, a brief symptom remission after 24h precedes severe liver failure — maintain hydration (ORS) and urgent clinical evacuation.',
    ],
  },
];

const MORSE_MAP: Record<string, string> = {
  A: '.-', B: '-...', C: '-.-.', D: '-..', E: '.', F: '..-.', G: '--.', H: '....', I: '..',
  J: '.---', K: '-.-', L: '.-..', M: '--', N: '-.', O: '---', P: '.--.', Q: '--.-', R: '.-.',
  S: '...', T: '-', U: '..-', V: '...-', W: '.--', X: '-..-', Y: '-.--', Z: '--..',
  '0': '-----', '1': '.----', '2': '..---', '3': '...--', '4': '....-', '5': '.....',
  '6': '-....', '7': '--...', '8': '---..', '9': '----.',
};

export function MedicalVaultSystem({
  snap,
  initialTab,
  standaloneTab,
  onTabChange,
}: {
  snap: SystemSnapshot;
  initialTab?: { tab: MedTab; nonce: number } | null;
  standaloneTab?: MedTab;
  onTabChange?: (tab: MedTab) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [tab, setTab] = useState<MedTab>(() => standaloneTab || initialTab?.tab || 'triage');

  useEffect(() => {
    if (standaloneTab) {
      setTab(standaloneTab);
      return;
    }
    if (initialTab?.tab) setTab(initialTab.tab);
  }, [initialTab, standaloneTab]);

  const selectTab = (next: MedTab) => {
    setTab(next);
    onTabChange?.(next);
  };
  const [pendingStockDraft, setPendingStockDraft] = useState<StockDraft | null>(null);

  // --- Tab 1: START Triage Wizard + Case Log + 110 BPM KPR Metronome ---
  const [tStep, setTStep] = useState<'walk' | 'breath' | 'airway' | 'rate' | 'perfusion' | 'mental' | 'done'>('walk');
  const [tResult, setTResult] = useState<{ code: TriageCode; reason: string } | null>(null);
  const [caseTag, setCaseTag] = useState(isEn ? 'Patient-1' : 'Hasta-1');
  const [caseNote, setCaseNote] = useState('');
  const [cases, setCases] = useState<TriageCase[]>(() => {
    try { return JSON.parse(localStorage.getItem('siginak_triage_cases') || '[]'); } catch { return []; }
  });
  const [medAiQ, setMedAiQ] = useState('');
  const [medAiAns, setMedAiAns] = useState('');
  const [medAiBusy, setMedAiBusy] = useState(false);
  const [medAiSwitching, setMedAiSwitching] = useState(false);
  const [medAiImg, setMedAiImg] = useState<string | null>(null);
  const medImgInputRef = useRef<HTMLInputElement>(null);

  const clinicalModels = snap.models.filter((m) => /medgemma|txgemma/i.test(m.filename));
  const activeClinical = Boolean(snap.services.active_ai_model && /medgemma|txgemma/i.test(snap.services.active_ai_model));

  const switchToClinicalModel = async (filename: string, layers: number, ctx: number) => {
    setMedAiSwitching(true);
    try {
      await fetch('/api/ai/switch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          ...snap.ai_config,
          model: filename,
          gpu_layers: layers,
          context_size: ctx,
        }),
      });
    } catch {}
    setMedAiSwitching(false);
  };

  const askClinicalAi = async (customPrompt?: string) => {
    const q = (customPrompt ?? medAiQ).trim();
    if (!q || medAiBusy) return;
    setMedAiBusy(true);
    setMedAiAns('');
    try {
      const r = await fetch('/api/ai/chat-stream', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          query: q,
          use_rag: true,
          images: medAiImg ? [medAiImg] : [],
          persona_system: isEn
            ? 'You are an offline emergency medical field support assistant running MedGemma 2 / TxGemma under HAI-DEF notice. State explicitly that your answer is decision-support only and never replaces a licensed physician. Highlight red-flag symptoms clearly and cite local PDFs when available.'
            : 'Sen HAI-DEF lisanslı çevrimdışı tıbbi saha destek asistanısın (MedGemma 2 / TxGemma). Cevabının başında bunun kesin tanı veya reçete olmadığını, yalnızca acil ön bilgi desteği olduğunu belirt; kırmızı bayrak belirtileri ve güvenli müdahale adımlarını sırala.',
        }),
      });
      if (!r.ok || !r.body) {
        const j = await r.json().catch(() => null);
        setMedAiAns(j?.error || (isEn ? 'Start local KoboldCpp / MedGemma service first.' : 'Önce yerel Yapay Zeka (KoboldCpp / MedGemma) motorunu başlatın.'));
        setMedAiBusy(false);
        return;
      }
      const reader = r.body.getReader();
      const dec = new TextDecoder();
      let buf = '';
      let acc = '';
      while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        const lines = buf.split('\n');
        buf = lines.pop() || '';
        for (const ln of lines) {
          if (!ln.startsWith('data: ')) continue;
          try {
            const ev = JSON.parse(ln.slice(6));
            if (ev.type === 'token' && ev.text) {
              acc += ev.text;
              setMedAiAns(acc);
            } else if (ev.type === 'error' && ev.text) {
              acc += `\n[${ev.text}]`;
              setMedAiAns(acc);
            }
          } catch {}
        }
      }
    } catch {
      setMedAiAns(isEn ? 'Offline AI endpoint unreachable.' : 'Yerel AI servisine ulaşılamadı.');
    } finally {
      setMedAiBusy(false);
    }
  };

  useEffect(() => {
    const reload = () => {
      fetch('/api/disk-state')
        .then((r) => (r.ok ? r.json() : null))
        .then((j) => {
          if (j && Array.isArray(j.triage_cases)) {
            setCases(j.triage_cases);
            try { localStorage.setItem('siginak_triage_cases', JSON.stringify(j.triage_cases)); } catch {}
          }
        })
        .catch(() => {});
    };
    reload();
    window.addEventListener('siginak-sync', reload);
    return () => window.removeEventListener('siginak-sync', reload);
  }, [snap.usb_root]);

  const syncCasesToDisk = (next: TriageCase[]) => {
    setCases(next);
    try { localStorage.setItem('siginak_triage_cases', JSON.stringify(next)); } catch {}
    fetch('/api/disk-state', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ create_marker: false, triage_cases: next }),
    }).catch(() => {});
  };

  const [cprOn, setCprOn] = useState(false);
  const [cprSound, setCprSound] = useState(true);
  const [cprBeat, setCprBeat] = useState(0);
  const audioCtxRef = useRef<AudioContext | null>(null);

  useEffect(() => {
    if (!cprOn) return;
    const intervalMs = Math.round(60000 / 110); // 110 BPM
    const id = setInterval(() => {
      setCprBeat((b) => (b + 1) % 32);
      if (cprSound) {
        try {
          const ctx = audioCtxRef.current || new AudioContext();
          audioCtxRef.current = ctx;
          const osc = ctx.createOscillator();
          const g = ctx.createGain();
          osc.frequency.value = 880;
          g.gain.setValueAtTime(0.18, ctx.currentTime);
          g.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.08);
          osc.connect(g);
          g.connect(ctx.destination);
          osc.start();
          osc.stop(ctx.currentTime + 0.09);
        } catch {}
      }
    }, intervalMs);
    return () => clearInterval(id);
  }, [cprOn, cprSound]);

  useEffect(() => {
    return () => {
      morseCancelRef.current = true;
      try { audioCtxRef.current?.close(); } catch {}
    };
  }, []);

  const finishTriage = (code: TriageCode, reason: string) => {
    setTResult({ code, reason });
    setTStep('done');
  };

  const resetTriage = () => {
    setTResult(null);
    setTStep('walk');
  };

  const saveCase = (code: TriageCode) => {
    const next: TriageCase[] = [
      { id: String(Date.now()), tag: caseTag.trim() || (isEn ? 'Case' : 'Vaka'), code, note: caseNote.trim() || (tResult?.reason || ''), ts: new Date().toLocaleTimeString(isEn ? 'en-US' : 'tr-TR') },
      ...cases,
    ].slice(0, 60);
    syncCasesToDisk(next);
    setCaseTag(`${isEn ? 'Patient' : 'Hasta'}-${next.length + 1}`);
    setCaseNote('');
  };

  const exportCasesCsv = () => {
    const header = isEn ? 'Code,Patient,Time,Note' : 'Kod,Hasta,Saat,Not';
    const rows = [header, ...cases.map((c) => `"${c.code}","${c.tag.replace(/"/g, '""')}","${c.ts}","${c.note.replace(/"/g, '""')}"`)].join('\n');
    const url = URL.createObjectURL(new Blob([rows], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = isEn ? 'shelter_triage_log.csv' : 'siginak_triyaj_kayitlari.csv';
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  // --- Tab 2: Calculators (Water, Burns Parkland, Radiation 7/10, Shelter Air) ---
  const [liters, setLiters] = useState(10);
  const [turbid, setTurbid] = useState(false);
  const drops = liters * (turbid ? 4 : 2);

  const [weightKg, setWeightKg] = useState(70);
  const [burnAreas, setBurnAreas] = useState<Record<string, boolean>>({ bas: false, onGovde: true, arkaGovde: false, solKol: true, sagKol: false, solBacak: false, sagBacak: false, perine: false });
  const burnPct = (burnAreas.bas ? 9 : 0) + (burnAreas.onGovde ? 18 : 0) + (burnAreas.arkaGovde ? 18 : 0) + (burnAreas.solKol ? 9 : 0) + (burnAreas.sagKol ? 9 : 0) + (burnAreas.solBacak ? 18 : 0) + (burnAreas.sagBacak ? 18 : 0) + (burnAreas.perine ? 1 : 0);
  const parkland24hMl = 4 * weightKg * burnPct;

  const [radInit, setRadInit] = useState(100);
  const [hoursAfter, setHoursAfter] = useState(49);
  const radNow = hoursAfter >= 1 ? radInit * Math.pow(hoursAfter, -1.2) : radInit;

  const [roomVol, setRoomVol] = useState(40);
  const [peopleCnt, setPeopleCnt] = useState(4);
  const shelterHours = ((roomVol * 0.04) / Math.max(1, peopleCnt * 0.025));

  // --- Tab 3: NOMAD ---
  const [nomad, setNomad] = useState<Record<string, any>>({});
  const [nomQ, setNomQ] = useState('');
  const [nomFilter, setNomFilter] = useState<'ALL' | 'home' | 'natural' | 'condition'>('ALL');
  const [nomTr, setNomTr] = useState<Record<string, { title: string; body: string }>>({});
  const [nomTrBusy, setNomTrBusy] = useState(false);

  useEffect(() => {
    fetch('/api/rag/nomad').then((r) => r.json()).then(setNomad).catch(() => {});
  }, [snap.usb_root]);

  const rawConds: any[] = Array.isArray(nomad.conditions?.conditions) ? nomad.conditions.conditions : [];
  const homeRem: any[] = Array.isArray(nomad.home_remedies?.remedies) ? nomad.home_remedies.remedies : [];
  const natRem: any[] = Array.isArray(nomad.natural_remedies?.remedies) ? nomad.natural_remedies.remedies : [];
  const kindLabel = (k: 'home' | 'natural' | 'condition') =>
    k === 'home' ? (isEn ? 'Home Remedy' : 'Ev Reçetesi')
    : k === 'natural' ? (isEn ? 'Herbal / Natural' : 'Bitkisel')
    : (isEn ? 'Condition' : 'Belirti / Durum');

  const allNomad: any[] = [
    ...homeRem.map((r) => ({ ...r, _k: 'home' as const })),
    ...natRem.map((r) => ({ ...r, _k: 'natural' as const })),
    ...rawConds.map((c) => ({ ...c, _k: 'condition' as const })),
  ];
  const filteredNomad = allNomad
    .filter((c) => (nomFilter === 'ALL' || c._k === nomFilter) && (!nomQ.trim() || JSON.stringify(c).toLowerCase().includes(nomQ.toLowerCase())))
    .slice(0, 35);

  const translateNomadCard = async (key: string, title: string, body: string) => {
    try {
      const r = await fetch('/api/translate/translate-batch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ items: [title, body.slice(0, 12000)], source: 'en', target: 'tr' }),
      });
      const j = await r.json();
      const trs = j.translatedItems || [];
      setNomTr((p) => ({ ...p, [key]: { title: trs[0] || title, body: trs[1] || body } }));
    } catch {}
  };

  const translateVisibleNomad = async () => {
    setNomTrBusy(true);
    for (let i = 0; i < Math.min(filteredNomad.length, 10); i++) {
      const c = filteredNomad[i];
      const key = `${c._k}_${c.slug || i}`;
      if (nomTr[key]) continue;
      const t = c.name || c.label || c.title || `Entry #${i + 1}`;
      const b = [c.how || c.uses || (Array.isArray(c.searchTerms) ? c.searchTerms.join(', ') : '') || c.description || '', c.cautions ? `Caution: ${c.cautions}` : ''].filter(Boolean).join('\n');
      await translateNomadCard(key, t, b);
    }
    setNomTrBusy(false);
  };

  // --- Tab 4: Vault Files, AES-256-GCM Client Vault, Password Gen & Visual/Audio SOS Morse ---
  const [vaultFiles, setVaultFiles] = useState<{ name: string; size_bytes: number }[]>([]);
  const [vaultPass, setVaultPass] = useState('');
  const [vaultNoteTitle, setVaultNoteTitle] = useState('');
  const [vaultNoteBody, setVaultNoteBody] = useState('');
  const [vaultBusy, setVaultBusy] = useState(false);
  const [vaultMsg, setVaultMsg] = useState('');
  const [decryptedNote, setDecryptedNote] = useState<{ name: string; text: string } | null>(null);
  const vaultFileInputRef = useRef<HTMLInputElement>(null);

  const [morseMsg, setMorseMsg] = useState('SOS');
  const [morsePlaying, setMorsePlaying] = useState(false);
  const [morseLit, setMorseLit] = useState(false);
  const [pwLen, setPwLen] = useState(20);
  const [genPw, setGenPw] = useState('');

  const loadVaultFiles = () => {
    fetch('/api/vault/files').then((r) => r.json()).then((j) => setVaultFiles(j.files || [])).catch(() => {});
  };

  useEffect(() => {
    loadVaultFiles();
  }, [snap.usb_root]);

  const toMorseStr = (s: string) => s.toUpperCase().split('').map((ch) => MORSE_MAP[ch] || (ch === ' ' ? '/' : '')).filter(Boolean).join(' ');

  const morseCancelRef = useRef(false);
  const [cyberOpen, setCyberOpen] = useState(false);

  const playMorse = async () => {
    if (morsePlaying) {
      morseCancelRef.current = true;
      setMorsePlaying(false);
      setMorseLit(false);
      return;
    }
    morseCancelRef.current = false;
    setMorsePlaying(true);
    const code = toMorseStr(morseMsg || 'SOS');
    const unit = 110;
    const ctx = audioCtxRef.current || new AudioContext();
    audioCtxRef.current = ctx;
    for (const sym of code) {
      if (morseCancelRef.current) break;
      if (sym === '.' || sym === '-') {
        const dur = sym === '.' ? unit : unit * 3;
        setMorseLit(true);
        try {
          const osc = ctx.createOscillator();
          const g = ctx.createGain();
          osc.frequency.value = 740;
          g.gain.setValueAtTime(0.22, ctx.currentTime);
          osc.connect(g); g.connect(ctx.destination);
          osc.start(); osc.stop(ctx.currentTime + dur / 1000);
        } catch {}
        await new Promise((r) => setTimeout(r, dur));
        setMorseLit(false);
        await new Promise((r) => setTimeout(r, unit));
      } else {
        await new Promise((r) => setTimeout(r, unit * 2));
      }
    }
    setMorseLit(false);
    setMorsePlaying(false);
  };

  const makePassword = () => {
    const chars = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*-_';
    const maxValid = Math.floor(0x100000000 / chars.length) * chars.length;
    const result: string[] = [];
    const buf = new Uint32Array(1);
    while (result.length < pwLen) {
      crypto.getRandomValues(buf);
      if (buf[0] < maxValid) {
        result.push(chars[buf[0] % chars.length]);
      }
    }
    setGenPw(result.join(''));
  };

  const encryptAndSaveVault = async (bytes: Uint8Array, rawName: string, mime: string) => {
    if (!vaultPass || vaultPass.length < 4) {
      setVaultMsg(isEn ? 'Enter at least a 4-char passphrase first.' : 'Önce en az 4 karakterli bir kasa parolası girin.');
      return;
    }
    setVaultBusy(true);
    setVaultMsg('');
    try {
      const safeBase = rawName.replace(/[^A-Za-z0-9._-]+/g, '_').replace(/^_+|_+$/g, '') || 'vault_item';
      const outName = safeBase.endsWith('.sgvault') ? safeBase : `${safeBase}.sgvault`;
      const encBlob = await encryptVaultBlob(bytes, rawName, mime, vaultPass);
      const r = await fetch(`/api/fs/upload?dir=${encodeURIComponent('07_KISISEL_YEDEK_SIFRELI')}&filename=${encodeURIComponent(outName)}`, {
        method: 'POST',
        body: encBlob,
      });
      const j = await r.json().catch(() => null);
      if (r.ok && j?.ok) {
        setVaultMsg(isEn ? `Encrypted (AES-256-GCM) & saved: ${outName}` : `AES-256-GCM ile şifrelendi & diske kaydedildi: ${outName}`);
        setVaultNoteTitle('');
        setVaultNoteBody('');
        loadVaultFiles();
      } else {
        const url = URL.createObjectURL(encBlob);
        const a = document.createElement('a');
        a.href = url;
        a.download = outName;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1500);
        setVaultMsg(isEn ? `Encrypted locally & downloaded (${j?.error || 'disk write blocked'}).` : `Yerelde şifrelenip indirildi (${j?.error || 'disk yazma kapalı'}).`);
      }
    } catch (e: any) {
      setVaultMsg(String(e?.message || e));
    }
    setVaultBusy(false);
  };

  const handleDecryptVaultFile = async (filename: string) => {
    if (!vaultPass) {
      setVaultMsg(isEn ? 'Enter the vault passphrase above to decrypt.' : 'Şifre çözmek için yukarıdaki kasa parolasını girin.');
      return;
    }
    setVaultBusy(true);
    setVaultMsg('');
    setDecryptedNote(null);
    try {
      const r = await fetch(`/api/vault/file/${encodeURIComponent(filename)}`);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const buf = await r.arrayBuffer();
      const dec = await decryptVaultBlob(buf, vaultPass);
      if (dec.mime.startsWith('text/')) {
        setDecryptedNote({ name: dec.name, text: new TextDecoder().decode(dec.bytes) });
      } else {
        const outBytes = dec.bytes.buffer.slice(dec.bytes.byteOffset, dec.bytes.byteOffset + dec.bytes.byteLength) as ArrayBuffer;
        const url = URL.createObjectURL(new Blob([outBytes], { type: dec.mime }));
        const a = document.createElement('a');
        a.href = url;
        a.download = dec.name;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1500);
      }
      setVaultMsg(isEn ? `Decrypted locally: ${dec.name}` : `Başarıyla çözüldü (tarayıcı içi): ${dec.name}`);
    } catch {
      setVaultMsg(isEn ? 'Decryption failed: wrong passphrase or invalid .sgvault file.' : 'Şifre çözülemedi: parola hatalı veya geçersiz .sgvault dosyası.');
    }
    setVaultBusy(false);
  };

  const burnAreaLabels: [string, string, string][] = [
    ['bas', 'Baş (%9)', 'Head (%9)'],
    ['onGovde', 'Gövde Ön (%18)', 'Front Torso (%18)'],
    ['arkaGovde', 'Gövde Arka (%18)', 'Back Torso (%18)'],
    ['solKol', 'Sol Kol (%9)', 'Left Arm (%9)'],
    ['sagKol', 'Sağ Kol (%9)', 'Right Arm (%9)'],
    ['solBacak', 'Sol Bacak (%18)', 'Left Leg (%18)'],
    ['sagBacak', 'Sağ Bacak (%18)', 'Right Leg (%18)'],
    ['perine', 'Perine (%1)', 'Perineum (%1)'],
  ];

  const triageDisplayCode = (c: TriageCode) =>
    isEn ? ({ KIRMIZI: 'RED', SARI: 'YELLOW', YESIL: 'GREEN', SIYAH: 'BLACK' }[c]) : c;

  return (
    <div className="space-y-4">
      <div className="rounded-lg border border-[#dc2626]/40 bg-[#93000a]/25 px-3.5 py-2 text-xs text-[#ffdad6] flex flex-wrap items-center justify-between gap-2">
        <span>
          <AlertTriangle className="inline h-4 w-4 text-[#f59e0b] mr-1.5" />
          <b>{isEn ? 'CLINICAL SAFETY SHIELD (HAI-DEF):' : 'KLİNİK GÜVENLİK KALKANI (HAI-DEF):'}</b>{' '}
          {isEn
            ? 'Field triage checklists & MedGemma 2 / TxGemma AI outputs are strictly offline informational aids and NEVER replace a physician diagnosis or prescription.'
            : 'Triyaj adımları ve MedGemma 2 / TxGemma 9B yanıtları yalnızca çevrimdışı acil bilgi desteğidir; kesin hekim tanısı veya reçete yerine geçmez.'}
        </span>
        {activeClinical && (
          <span className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2 py-0.5 font-mono text-[10px] text-[#6ee7b7]">
            ⚕️ {snap.services.active_ai_model} (--jinja --useswa)
          </span>
        )}
      </div>

      <div className="rounded-xl border border-[#334155]/80 bg-[#111827] p-3.5 space-y-2.5">
        <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
          <Stethoscope className="h-4 w-4 text-[#10b981]" />
          <span>
            {standaloneTab === 'family_vault'
              ? (isEn ? 'Family Disaster Identity Card & Printable QR' : 'Aile Afet Kartı, Sağlık Kasası & QR Baskı')
              : standaloneTab === 'pills_barcode'
                ? (isEn ? 'Offline Pill Identifier & GS1/ITS Barcode Scanner' : 'Çevrimdışı İlaç Bulucu & İTS 2D Karekod Tarayıcı')
                : standaloneTab === 'flora_fungi'
                  ? (isEn ? 'Poisonous Flora & Mushroom Safety Lock' : 'Bitki & Mantar Tanıma + Ölümcül Zehirlenme Kilidi')
                  : standaloneTab === 'vault_sos'
                    ? (isEn ? 'Encrypted Personal Vault (.sgvault) & Morse SOS' : 'AES-256-GCM Şifreli Kasa & Mors Kodu SOS Vericisi')
                    : (isEn ? 'Field Medicine, START Triage, CBRN Calculators & Vault' : 'Saha Tıp, START Triyaj, KBRN Hesaplayıcıları & Kişisel Kasa')}
          </span>
        </div>
        {!standaloneTab && (
          <div className="flex flex-wrap gap-1.5 border-t border-[#1e293b] pt-2.5 text-xs font-semibold">
            {[
              ['triage', isEn ? '1. START Triage & CPR' : '1. START Triyaj & KPR', HeartPulse],
              ['calc_proto', isEn ? '2. Burns / CBRN / Water' : '2. Yanık / KBRN / Su', Calculator],
              ['nomad', isEn ? `3. NOMAD (${allNomad.length})` : `3. NOMAD (${allNomad.length}) & Çeviri`, Activity],
              ['vault_sos', isEn ? '4. Vault & Morse SOS' : '4. Şifreli Kasa & SOS', Lock],
              ['pills_barcode', isEn ? '5. Pill & Barcode' : '5. İlaç & İTS Barkod', ScanBarcode],
              ['flora_fungi', isEn ? '6. Flora & Toxicity' : '6. Bitki / Mantar Kilidi', Leaf],
              ['family_vault', isEn ? '7. Family Health QR' : '7. Aile Sağlık QR', ShieldCheck],
            ].map(([id, lbl, Icon]: any) => (
              <button
                key={id}
                onClick={() => selectTab(id as MedTab)}
                className={`whitespace-nowrap rounded-md border px-2.5 py-1.5 transition ${tab === id ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155]/80 bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'}`}
              >
                <Icon className="inline h-3.5 w-3.5 mr-1" />{lbl}
              </button>
            ))}
          </div>
        )}
      </div>

      {tab === 'triage' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          <div className="space-y-4 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-sm text-[#f8fafc]"><ShieldAlert className="inline h-4 w-4 text-[#f59e0b] mr-1" />{isEn ? 'Interactive START Triage Decision Tree' : 'Etkileşimli AFAD START Triyaj Karar Ağacı'}</h3>
              <button onClick={resetTriage} className="rounded border border-[#334155] px-2.5 py-1 text-xs text-[#cbd5e1]">{isEn ? 'Reset' : 'Sıfırla'}</button>
            </div>

            {tStep === 'walk' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 1: Can the patient walk?' : 'Adım 1: Yaralı yürüyebiliyor mu ("Yürüyebilenler buraya!" komutuna uyuyor mu)?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => finishTriage('YESIL', isEn ? 'Walking wounded (Minor / Delayed)' : 'Yürüyebiliyor (Hafif / Bekletilebilir yaralı)')} className="flex-1 rounded bg-[#10b981] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'YES — Walking (GREEN)' : 'EVET — Yürüyor (YEŞİL)'}</button>
                  <button onClick={() => setTStep('breath')} className="flex-1 rounded bg-[#38bdf8] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'NO — Unable to walk →' : 'HAYIR — Yürüyemiyor →'}</button>
                </div>
              </div>
            )}
            {tStep === 'breath' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 2: Is the patient breathing spontaneously?' : 'Adım 2: Spontan solunumu var mı?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => setTStep('rate')} className="flex-1 rounded bg-[#38bdf8] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'YES — Breathing →' : 'EVET — Nefes Alıyor →'}</button>
                  <button onClick={() => setTStep('airway')} className="flex-1 rounded bg-[#f59e0b] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'NO — Reposition Airway →' : 'HAYIR — Çene Pozisyonu Ver →'}</button>
                </div>
              </div>
            )}
            {tStep === 'airway' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 2b: Did breathing start after clearing & opening airway?' : 'Adım 2b: Ağız içi temizlenip baş-çene pozisyonu verilince nefes başladı mı?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => finishTriage('KIRMIZI', isEn ? 'Breathing started after airway opening — Immediate' : 'Hava yolu açılınca solunum başladı — Acil Hayati')} className="flex-1 rounded bg-[#dc2626] py-2.5 text-xs font-bold text-white">{isEn ? 'YES — Breathing (RED)' : 'EVET — Solunum Başladı (KIRMIZI)'}</button>
                  <button onClick={() => finishTriage('SIYAH', isEn ? 'No breathing after airway maneuver — Deceased' : 'Hava yolu açılmasına rağmen solunum yok — Eksitus/Öncelik Dışı')} className="flex-1 rounded border border-[#64748b] bg-[#1e293b] py-2.5 text-xs font-bold text-white">{isEn ? 'NO — Apneic (BLACK)' : 'HAYIR — Solunum Yok (SİYAH)'}</button>
                </div>
              </div>
            )}
            {tStep === 'rate' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 3: Respiratory rate > 30 breaths/min?' : 'Adım 3: Solunum hızı dakikada 30’un üstünde mi (çok hızlı/yüzeysel)?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => finishTriage('KIRMIZI', isEn ? 'RR > 30/min — Immediate' : 'Solunum > 30 / dk — Acil Hayati (Şok/Solunum yetmezliği)')} className="flex-1 rounded bg-[#dc2626] py-2.5 text-xs font-bold text-white">{isEn ? 'YES (>30/min) — RED' : 'EVET (>30 / dk) — KIRMIZI'}</button>
                  <button onClick={() => setTStep('perfusion')} className="flex-1 rounded bg-[#38bdf8] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'NO (<30/min) →' : 'HAYIR (<30 / dk) →'}</button>
                </div>
              </div>
            )}
            {tStep === 'perfusion' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 4: Radial pulse present OR capillary refill < 2 seconds?' : 'Adım 4: Bilekte radyal nabız alınıyor mu VEYA tırnak basınca 2 saniyeden kısa sürede pembeleşiyor mu?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => setTStep('mental')} className="flex-1 rounded bg-[#38bdf8] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'YES (Normal Perfusion) →' : 'EVET (Perfüzyon Normal) →'}</button>
                  <button onClick={() => finishTriage('KIRMIZI', isEn ? 'No radial pulse / cap refill > 2s — Control bleeding (RED)' : 'Radyal nabız yok / kapiller dolum >2sn — Acil Şok/Kanama')} className="flex-1 rounded bg-[#dc2626] py-2.5 text-xs font-bold text-white">{isEn ? 'NO — Shock Control (RED)' : 'HAYIR — Kanama Kontrolü + KIRMIZI'}</button>
                </div>
              </div>
            )}
            {tStep === 'mental' && (
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-4 space-y-3">
                <div className="text-sm font-bold text-[#7bd0ff]">{isEn ? 'Step 5: Follows simple commands ("Squeeze my hand")?' : 'Adım 5: Basit emirlere uyabiliyor mu ("Elini sık" / bilinci yerinde mi)?'}</div>
                <div className="flex gap-2">
                  <button onClick={() => finishTriage('SARI', isEn ? 'Stable vitals & mentation, non-ambulatory — Delayed (YELLOW)' : 'Solunum, dolaşım ve bilinç stabil ancak yürüyemiyor — SARI')} className="flex-1 rounded bg-[#f59e0b] py-2.5 text-xs font-bold text-[#0b1120]">{isEn ? 'YES — Stable (YELLOW)' : 'EVET — Stabil (SARI)'}</button>
                  <button onClick={() => finishTriage('KIRMIZI', isEn ? 'Altered mental status / unable to obey — Immediate (RED)' : 'Bilinç bozuk / emirlere uymuyor — KIRMIZI')} className="flex-1 rounded bg-[#dc2626] py-2.5 text-xs font-bold text-white">{isEn ? 'NO — Altered (RED)' : 'HAYIR — Bilinç Kapalı (KIRMIZI)'}</button>
                </div>
              </div>
            )}
            {tStep === 'done' && tResult && (
              <div className={`rounded border p-4 space-y-3 ${
                tResult.code === 'KIRMIZI' ? 'border-[#dc2626] bg-[#93000a]/40 text-[#ffdad6]' :
                tResult.code === 'SARI' ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]' :
                tResult.code === 'YESIL' ? 'border-[#10b981] bg-[#10b981]/20 text-[#56e5a9]' :
                'border-[#64748b] bg-[#1e293b] text-[#e2e8f0]'
              }`}>
                <div className="flex items-center justify-between gap-2">
                  <div className="text-lg font-black font-mono">
                    {isEn ? 'RESULT:' : 'KARAR:'} {triageDisplayCode(tResult.code)} {isEn ? 'TAG' : 'KOD'}
                  </div>
                  <OfflineTtsButton
                    isEn={isEn}
                    compact={false}
                    language={isEn ? 'en' : 'tr'}
                    text={`${triageDisplayCode(tResult.code)}. ${tResult.reason}`}
                  />
                </div>
                <div className="text-xs">{tResult.reason}</div>
                <div className="flex flex-wrap gap-2 pt-2">
                  <input value={caseTag} onChange={(e) => setCaseTag(e.target.value)} placeholder={isEn ? 'Patient tag' : 'Hasta etiketi'} className="w-28 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-xs text-[#f8fafc]" />
                  <input value={caseNote} onChange={(e) => setCaseNote(e.target.value)} placeholder={isEn ? 'Injury / treatment note...' : 'Yara/müdahale notu...'} className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-xs text-[#f8fafc]" />
                  <OfflineVoiceMic
                    compact
                    isEn={isEn}
                    hasWhisper={snap.services.has_whisper}
                    aiAlive={snap.services.ai}
                    promptHint={isEn ? 'START triage patient condition, airway, pulse, bleeding note.' : 'AFAD START triyaj yaralı bilinci, solunum, nabız, kanama ve müdahale notu.'}
                    onTranscript={(txt) => setCaseNote((prev) => (prev.trim() ? `${prev.trim()} ${txt}` : txt))}
                  />
                  <button onClick={() => saveCase(tResult.code)} className="rounded bg-[#f59e0b] px-3 py-1 text-xs font-bold text-[#0b1120]">
                    <Plus className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Add Log' : 'Deftere Ekle'}
                  </button>
                </div>
              </div>
            )}

            <div className="rounded border border-[#334155] bg-[#0b1120] p-4 space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="font-bold text-sm text-[#f8fafc]"><HeartPulse className="inline h-4 w-4 text-[#dc2626] mr-1" />{isEn ? '110 BPM CPR Metronome' : '110 BPM Kalp Masajı (KPR) Metronomu'}</div>
                <div className="flex gap-2">
                  <button onClick={() => setCprSound((v) => !v)} className="rounded border border-[#334155] p-1.5 text-xs text-[#cbd5e1]" title={isEn ? 'Mute/Unmute' : 'Ses açık/kapalı'}>
                    {cprSound ? <Volume2 className="h-3.5 w-3.5 text-[#56e5a9]" /> : <VolumeX className="h-3.5 w-3.5 text-[#94a3b8]" />}
                  </button>
                  <button onClick={() => { setCprBeat(0); setCprOn((v) => !v); }} className={`rounded px-3 py-1 text-xs font-bold ${cprOn ? 'bg-[#dc2626] text-white' : 'bg-[#f59e0b] text-[#0b1120]'}`}>
                    {cprOn ? (isEn ? 'Stop' : 'Durdur') : (isEn ? 'Start 110 BPM' : '110 BPM Başlat')}
                  </button>
                </div>
              </div>
              <div className="flex items-center justify-between text-xs font-mono">
                <span className="text-[#94a3b8]">{isEn ? 'Cycle: 30 Compressions (5–6 cm depth) : 2 Rescue Breaths' : 'Döngü: 30 Göğüs Basısı (5–6 cm derinlik) : 2 Kurtarıcı Solunum'}</span>
                <span className={`px-3 py-1 rounded font-bold ${cprBeat >= 30 ? 'bg-[#38bdf8] text-[#0b1120]' : cprOn ? 'bg-[#dc2626] text-white animate-pulse' : 'bg-[#111827] text-[#cbd5e1]'}`}>
                  {cprBeat >= 30 ? `${isEn ? 'BREATH' : 'NEFES'} (${cprBeat - 29}/2)` : `${isEn ? 'PUSH' : 'BASI'}: ${cprBeat + 1} / 30`}
                </span>
              </div>
            </div>
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-bold text-[#6ee7b7]">
                  ⚕️ {isEn ? 'MedGemma 2 / TxGemma 9B Clinical Assist' : 'MedGemma 2 / TxGemma 9B Klinik AI Destek'}
                </span>
                {clinicalModels.length > 0 ? (
                  <div className="flex flex-wrap gap-1">
                    {clinicalModels.map((cm) => {
                      const isCur = snap.services.active_ai_model === cm.filename;
                      return (
                        <button
                          key={cm.filename}
                          type="button"
                          disabled={medAiSwitching}
                          onClick={() => void switchToClinicalModel(cm.filename, cm.recommended_layers, cm.recommended_ctx)}
                          className={`rounded border px-2 py-0.5 font-mono text-[10px] ${
                            isCur
                              ? 'border-[#10b981] bg-[#10b981] text-[#0b1120] font-bold'
                              : 'border-[#334155] bg-[#111827] text-[#cbd5e1] hover:border-[#f59e0b]'
                          }`}
                        >
                          {isCur ? '✓ ' : '⚡ '}{cm.filename.replace(/\.gguf$/i, '').slice(0, 22)}
                        </button>
                      );
                    })}
                  </div>
                ) : (
                  <span className="font-mono text-[10px] text-[#94a3b8]">
                    {isEn ? 'Install MedGemma 2 E4B / TxGemma 9B in Setup' : 'Kurulumdan MedGemma 2 E4B / TxGemma 9B kurun'}
                  </span>
                )}
              </div>
              <div className="flex gap-1.5 items-center">
                <input
                  ref={medImgInputRef}
                  type="file"
                  accept="image/*"
                  className="hidden"
                  onChange={async (e) => {
                    const f = e.target.files?.[0];
                    e.target.value = '';
                    if (f) {
                      try { setMedAiImg(await compressImageToDataUrl(f, 1024)); } catch {}
                    }
                  }}
                />
                <button
                  type="button"
                  onClick={() => medImgInputRef.current?.click()}
                  title={isEn ? 'Attach clinical/wound photo (requires MedGemma 2 mmproj)' : 'Yara/ilaç kutusu görseli ekle (MedGemma 2 mmproj ile)'}
                  className="rounded border border-[#334155] bg-[#111827] p-1.5 text-[#7bd0ff] hover:border-[#38bdf8]"
                >
                  <Camera className="h-3.5 w-3.5" />
                </button>
                <input
                  value={medAiQ}
                  onChange={(e) => setMedAiQ(e.target.value)}
                  onKeyDown={(e) => { if (e.key === 'Enter') void askClinicalAi(); }}
                  placeholder={isEn ? 'Ask clinical triage or drug interaction question...' : 'Klinik bulgu, yanık pansumanı veya ilaç etkileşimi sorun...'}
                  className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1 text-xs text-[#f8fafc]"
                />
                <button
                  type="button"
                  disabled={medAiBusy || !medAiQ.trim()}
                  onClick={() => void askClinicalAi()}
                  className="rounded bg-[#10b981] px-2.5 py-1 text-xs font-bold text-[#0b1120] disabled:opacity-50"
                >
                  <Send className="inline h-3 w-3 mr-1" />{medAiBusy ? '...' : (isEn ? 'Ask' : 'Danış')}
                </button>
              </div>
              {medAiImg && (
                <div className="flex items-center gap-2 text-[10px] text-[#7bd0ff]">
                  <img src={medAiImg} alt="clinical" className="h-10 w-10 rounded object-cover border border-[#334155]" />
                  <span>{isEn ? 'Photo attached (mmproj)' : 'Görsel eklendi (mmproj)'}</span>
                  <button type="button" onClick={() => setMedAiImg(null)} className="text-[#ffb4ab]"><X className="h-3.5 w-3.5" /></button>
                </div>
              )}
              {medAiAns && (
                <div className="rounded border border-[#334155] bg-[#111827] p-2.5 space-y-1.5">
                  <div className="flex items-center justify-between text-[10px] text-[#ffc174]">
                    <span>⚕️ {isEn ? 'Non-Diagnostic Field Summary' : 'Teşhis Niteliği Taşımayan Saha Özeti'}</span>
                    <OfflineTtsButton isEn={isEn} language={isEn ? 'en' : 'tr'} text={medAiAns} />
                  </div>
                  <div className="whitespace-pre-line text-xs text-[#e2e8f0] leading-relaxed">{medAiAns}</div>
                </div>
              )}
            </div>
          </div>

          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6 flex flex-col">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-sm text-[#f8fafc]">{isEn ? `Field Triage Logbook (${cases.length})` : `Saha Hasta & Triyaj Kayıt Defteri (${cases.length})`}</h3>
              {cases.length > 0 && (
                <button onClick={exportCasesCsv} className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1 text-xs font-semibold text-[#7bd0ff]">
                  {isEn ? 'Export .CSV' : '.CSV İndir'}
                </button>
              )}
            </div>
            <div className="flex-1 max-h-[420px] overflow-y-auto space-y-2">
              {cases.map((c) => (
                <div key={c.id} className="flex items-center justify-between gap-2 rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs">
                  <div className="min-w-0">
                    <span className={`mr-2 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                      c.code === 'KIRMIZI' ? 'bg-[#dc2626] text-white' : c.code === 'SARI' ? 'bg-[#f59e0b] text-[#0b1120]' : c.code === 'YESIL' ? 'bg-[#10b981] text-[#0b1120]' : 'bg-[#334155] text-white'
                    }`}>{triageDisplayCode(c.code)}</span>
                    <b className="text-[#f8fafc]">{c.tag}</b> <span className="text-[#94a3b8]">• {c.ts}</span>
                    <div className="mt-0.5 text-[#cbd5e1] truncate">{c.note}</div>
                  </div>
                  <button onClick={() => syncCasesToDisk(cases.filter((x) => x.id !== c.id))} className="text-[#94a3b8] hover:text-[#ffb4ab]">
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              ))}
              {cases.length === 0 && (
                <p className="text-xs text-[#94a3b8]">
                  {isEn ? 'No cases logged yet. Complete the START wizard on the left to add a patient record.' : 'Henüz kayıt eklenmedi. Soldaki START sihirbazından karar üretip deftere kaydedebilirsiniz.'}
                </p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'calc_proto' && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
              <div className="font-bold text-sm text-[#f8fafc]"><Droplets className="inline h-4 w-4 text-[#38bdf8] mr-1" />{isEn ? 'Water Chlorination (5% NaClO) & WHO ORS' : 'Su Klorlama (%5 NaClO) & WHO ORS'}</div>
              <div className="flex justify-between text-xs"><span>{isEn ? 'Volume:' : 'Miktar:'}</span><span className="font-mono text-[#38bdf8]">{liters} {isEn ? 'Liters' : 'Litre'}</span></div>
              <input type="range" min={1} max={100} value={liters} onChange={(e) => setLiters(Number(e.target.value))} className="w-full accent-[#38bdf8]" />
              <label className="flex items-center gap-2 text-xs text-[#cbd5e1]"><input type="checkbox" checked={turbid} onChange={(e) => setTurbid(e.target.checked)} className="accent-[#f59e0b]" />{isEn ? 'Cloudy water (filter & 2× dose)' : 'Bulanık su (süzüp 2× doz)'}</label>
              <div className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 p-2.5 font-mono text-xs text-[#ffc174]">
                {isEn ? `Dose: ${drops} drops (≈ ${(drops * 0.05).toFixed(1)} ml) • Wait 30 min` : <>Doz: <b>{drops} damla</b> (≈ {(drops * 0.05).toFixed(1)} ml) • 30 dk bekle</>}
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs text-[#cbd5e1]">
                {isEn
                  ? <><b>WHO ORS:</b> 1 L clean water + <b>6 tsp sugar</b> + <b>1/2 tsp salt</b>.</>
                  : <><b>WHO ORS:</b> 1 L temiz su + <b>6 çay kaşığı şeker</b> + <b>1/2 çay kaşığı tuz</b>.</>}
              </div>
            </div>

            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2.5">
              <div className="font-bold text-sm text-[#f8fafc]"><Flame className="inline h-4 w-4 text-[#f59e0b] mr-1" />{isEn ? 'Burn Area (Rule of Nines) & Parkland Fluid' : 'Yanık Alanı (Dokuzlar) & Parkland Sıvı'}</div>
              <div className="flex items-center justify-between text-xs">
                <span>{isEn ? 'Patient Weight (kg):' : 'Hasta Kilosu (kg):'}</span>
                <input type="number" min={5} max={200} value={weightKg} onChange={(e) => setWeightKg(Number(e.target.value) || 70)} className="w-20 rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-right" />
              </div>
              <div className="grid grid-cols-2 gap-1 text-[11px] text-[#cbd5e1]">
                {burnAreaLabels.map(([k, lblTr, lblEn]) => (
                  <label key={k} className="flex items-center gap-1.5 cursor-pointer">
                    <input type="checkbox" checked={Boolean(burnAreas[k])} onChange={(e) => setBurnAreas((p) => ({ ...p, [k]: e.target.checked }))} className="accent-[#f59e0b]" />{isEn ? lblEn : lblTr}
                  </label>
                ))}
              </div>
              <div className="rounded border border-[#38bdf8]/40 bg-[#0b1120] p-2.5 font-mono text-xs text-[#7bd0ff]">
                TBSA: <b>{burnPct}%</b> • {isEn ? '24h Fluid:' : '24s Sıvı:'} <b>{(parkland24hMl / 1000).toFixed(2)} L</b><br />
                {isEn ? 'First 8h:' : 'İlk 8 saat:'} <b>{Math.round(parkland24hMl / 16)} {isEn ? 'ml/h' : 'ml/saat'}</b> • {isEn ? 'Next 16h:' : 'Sonraki 16s:'} <b>{Math.round(parkland24hMl / 32)} {isEn ? 'ml/h' : 'ml/saat'}</b>
              </div>
            </div>

            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2.5">
              <div className="font-bold text-sm text-[#f8fafc]"><Radiation className="inline h-4 w-4 text-[#10b981] mr-1" />{isEn ? 'CBRN 7/10 Decay Rule & Shelter Air' : 'KBRN 7/10 Bozunma & Sığınak Hava'}</div>
              <div className="grid grid-cols-2 gap-2 text-xs">
                <label>{isEn ? 'H+1 Dose Rate (R/h)' : 'H+1 Doz (R/saat)'}<input type="number" value={radInit} onChange={(e) => setRadInit(Number(e.target.value) || 0)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono" /></label>
                <label>{isEn ? 'Hours Elapsed (H+t)' : 'Geçen Saat (H+t)'}<input type="number" value={hoursAfter} onChange={(e) => setHoursAfter(Number(e.target.value) || 1)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono" /></label>
              </div>
              <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 p-2 font-mono text-xs text-[#56e5a9]">
                {isEn
                  ? <>Est. Dose Rate: <b>{radNow.toFixed(2)} R/h</b> • KI: Adult 130mg, 3–18y 65mg, Infant 16mg</>
                  : <>Tahmini Doz Hızı: <b>{radNow.toFixed(2)} R/saat</b> • İyot KI: Yetişkin 130mg, 3–18y 65mg, Bebek 16mg</>}
              </div>
              <div className="grid grid-cols-2 gap-2 text-xs pt-1">
                <label>{isEn ? 'Room Volume (m³)' : 'Sığınak Hacmi (m³)'}<input type="number" value={roomVol} onChange={(e) => setRoomVol(Number(e.target.value) || 10)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono" /></label>
                <label>{isEn ? 'Occupants' : 'Kişi Sayısı'}<input type="number" value={peopleCnt} onChange={(e) => setPeopleCnt(Number(e.target.value) || 1)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono" /></label>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2 font-mono text-xs text-[#ffc174]">
                {isEn
                  ? <>Unventilated Shelter Safe Limit: <b>~{shelterHours.toFixed(1)} h</b></>
                  : <>Havasız Sığınak Emniyet Süresi: <b>~{shelterHours.toFixed(1)} saat</b> (HEPA/havalandırmasız)</>}
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
            {PROTOCOLS.map((pr) => (
              <div key={pr.title} className="rounded-lg border border-[#334155] bg-[#111827] p-3.5 space-y-2 text-xs">
                <div className="flex items-start justify-between gap-2">
                  <span className="font-bold text-[#f8fafc]"><BookOpen className="inline h-3.5 w-3.5 text-[#f59e0b] mr-1" />{isEn ? pr.titleEn : pr.title}</span>
                  <div className="flex items-center gap-1 shrink-0">
                    <OfflineTtsButton
                      isEn={isEn}
                      language={isEn ? 'en' : 'tr'}
                      text={`${isEn ? pr.titleEn : pr.title}. ${(isEn ? pr.stepsEn : pr.steps).join('. ')}`}
                    />
                    <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-1.5 py-0.5 font-mono text-[10px] text-[#7bd0ff]">{isEn ? pr.tagEn : pr.tag}</span>
                  </div>
                </div>
                <ol className="list-decimal pl-4 space-y-1 text-[#cbd5e1] leading-relaxed">
                  {(isEn ? pr.stepsEn : pr.steps).map((s, idx) => <li key={idx}>{s}</li>)}
                </ol>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'nomad' && (
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap gap-1.5 text-xs">
              {(['ALL', 'home', 'natural', 'condition'] as const).map((k) => (
                <button key={k} onClick={() => setNomFilter(k)} className={`rounded border px-2.5 py-1 font-semibold ${nomFilter === k ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]'}`}>
                  {k === 'ALL' ? (isEn ? `All (${allNomad.length})` : `Tümü (${allNomad.length})`) : kindLabel(k)}
                </button>
              ))}
            </div>
            <div className="flex gap-2">
              <input value={nomQ} onChange={(e) => setNomQ(e.target.value)} placeholder={isEn ? 'Search symptom / herb / condition...' : 'Belirti / bitki / durum ara...'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-xs text-[#f8fafc]" />
              <button disabled={nomTrBusy} onClick={translateVisibleNomad} className="rounded bg-[#38bdf8] px-3 py-1 text-xs font-bold text-[#0b1120] disabled:opacity-50">
                {nomTrBusy ? (isEn ? 'Translating...' : 'Çevriliyor...') : (isEn ? 'Translate Visible Entries to Turkish (Argos)' : 'Görünür Kayıtları Türkçeleştir (Argos)')}
              </button>
            </div>
          </div>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 max-h-[600px] overflow-y-auto">
            {filteredNomad.map((c, idx) => {
              const key = `${c._k}_${c.slug || idx}`;
              const tr = nomTr[key];
              const origTitle = c.name || c.label || c.title || `${isEn ? 'Entry' : 'Kayıt'} #${idx + 1}`;
              const origBody = [c.how || c.uses || (Array.isArray(c.searchTerms) ? c.searchTerms.join(', ') : '') || c.description || '', c.cautions ? `⚠ ${c.cautions}` : ''].filter(Boolean).join('\n');
              return (
                <div key={key} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-bold text-[#7bd0ff]">{tr ? tr.title : origTitle}</span>
                    <div className="flex items-center gap-1.5">
                      <span className="rounded border border-[#334155] px-1.5 py-0.5 text-[10px] text-[#94a3b8]">{c.category || kindLabel(c._k)}</span>
                      {!tr && (
                        <button onClick={() => translateNomadCard(key, origTitle, origBody)} className="rounded border border-[#f59e0b]/40 px-1.5 py-0.5 text-[10px] text-[#ffc174]">TR</button>
                      )}
                    </div>
                  </div>
                  <div className="text-[#cbd5e1] whitespace-pre-line leading-relaxed">{tr ? tr.body : origBody}</div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {tab === 'vault_sos' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Vault Files & Zero-Knowledge Browser WebCrypto Encryption */}
          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="font-bold text-sm text-[#f8fafc]">
                <Lock className="inline h-4 w-4 text-[#f59e0b] mr-1" />
                07_KISISEL_YEDEK_SIFRELI ({vaultFiles.length} {isEn ? 'files' : 'dosya'})
              </div>
              <div className="flex gap-1.5">
                <button
                  onClick={() => setCyberOpen((v) => !v)}
                  className="rounded border border-[#f59e0b]/50 bg-[#f59e0b]/15 px-3 py-1 text-xs font-bold text-[#ffc174]"
                >
                  {cyberOpen ? (isEn ? 'Close CyberChef' : 'CyberChef Kapat') : (isEn ? 'Open CyberChef In-App' : 'CyberChef Uygulamada Aç')}
                </button>
                <a href="/cyberchef/" target="_blank" rel="noreferrer" className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-xs font-bold text-[#7bd0ff]">
                  <ExternalLink className="inline h-3 w-3" />
                </a>
              </div>
            </div>
            {cyberOpen && (
              <div className="rounded-lg border border-[#38bdf8]/40 overflow-hidden bg-white">
                <iframe src="/cyberchef/" title="CyberChef Offline" className="h-[460px] w-full" />
              </div>
            )}

            {/* Client-side AES-256-GCM Vault Controls */}
            <div className="rounded border border-[#10b981]/35 bg-[#0b1120] p-3 space-y-2 text-xs">
              <div className="flex items-center justify-between font-bold text-[#56e5a9]">
                <span><Lock className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Browser-Only AES-256-GCM + PBKDF2 Vault (.sgvault)' : 'Tarayıcı İçi AES-256-GCM + PBKDF2 Şifreli Kasa (.sgvault)'}</span>
                <span className="font-mono text-[10px] text-[#94a3b8]">{isEn ? 'Key never leaves RAM' : 'Parola sunucuya gitmez'}</span>
              </div>
              <div className="flex flex-wrap gap-2">
                <input
                  type="password"
                  value={vaultPass}
                  onChange={(e) => setVaultPass(e.target.value)}
                  placeholder={isEn ? 'Vault Passphrase (min 4 chars)...' : 'Kasa Parolası (en az 4 karakter)...'}
                  className="flex-1 min-w-[160px] rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-mono text-xs text-[#f8fafc]"
                />
                <input
                  ref={vaultFileInputRef}
                  type="file"
                  className="hidden"
                  onChange={async (e) => {
                    const f = e.target.files?.[0];
                    e.target.value = '';
                    if (!f) return;
                    const ab = await f.arrayBuffer();
                    await encryptAndSaveVault(new Uint8Array(ab), f.name, f.type);
                  }}
                />
                <button
                  disabled={vaultBusy}
                  onClick={() => vaultFileInputRef.current?.click()}
                  className="rounded border border-[#10b981]/50 bg-[#10b981]/20 px-3 py-1.5 font-bold text-[#56e5a9] hover:bg-[#10b981]/30 disabled:opacity-50"
                >
                  <Upload className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Encrypt File' : 'Dosya Şifrele & Yedekle'}
                </button>
              </div>
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3 pt-1">
                <input
                  value={vaultNoteTitle}
                  onChange={(e) => setVaultNoteTitle(e.target.value)}
                  placeholder={isEn ? 'Secret note name (e.g. seeds.txt)' : 'Not adı (örn. tohum_yedek.txt)'}
                  className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-xs text-[#f8fafc]"
                />
                <input
                  value={vaultNoteBody}
                  onChange={(e) => setVaultNoteBody(e.target.value)}
                  placeholder={isEn ? 'Secret text / keys / ID notes...' : 'Gizli metin / anahtar / kimlik notu...'}
                  className="sm:col-span-2 rounded border border-[#334155] bg-[#111827] px-2 py-1 text-xs text-[#f8fafc]"
                />
              </div>
              <button
                disabled={vaultBusy || !vaultNoteBody.trim()}
                onClick={() => encryptAndSaveVault(new TextEncoder().encode(vaultNoteBody), (vaultNoteTitle.trim() || 'secret_note.txt'), 'text/plain')}
                className="w-full rounded bg-[#f59e0b] py-1.5 font-bold text-[#0b1120] disabled:opacity-40"
              >
                {isEn ? 'Encrypt Note & Save to Vault' : 'Notu Şifrele & Kasaya Kaydet'}
              </button>
              {vaultMsg && <div className="font-mono text-[11px] text-[#7bd0ff]">{vaultMsg}</div>}
              {decryptedNote && (
                <div className="rounded border border-[#38bdf8]/40 bg-[#111827] p-2 space-y-1">
                  <div className="flex justify-between font-mono text-[10px] text-[#56e5a9]">
                    <span>{decryptedNote.name}</span>
                    <button onClick={() => setDecryptedNote(null)} className="text-[#94a3b8]">✕</button>
                  </div>
                  <pre className="whitespace-pre-wrap break-all font-mono text-[11px] text-[#f8fafc]">{decryptedNote.text}</pre>
                </div>
              )}
            </div>

            <div className="max-h-[200px] overflow-y-auto divide-y divide-[#1e293b] rounded border border-[#1e293b] bg-[#0b1120] p-2 text-xs">
              {vaultFiles.map((f) => (
                <div key={f.name} className="flex items-center justify-between gap-2 py-1.5 px-2">
                  <span className="truncate font-mono text-[#e2e8f0]">{f.name}</span>
                  <div className="flex items-center gap-2 shrink-0">
                    <span className="text-[11px] text-[#94a3b8]">{(f.size_bytes / 1024).toFixed(1)} KB</span>
                    {f.name.endsWith('.sgvault') && (
                      <button
                        disabled={vaultBusy}
                        onClick={() => handleDecryptVaultFile(f.name)}
                        className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2 py-0.5 text-[10px] font-bold text-[#fcd34d]"
                      >
                        <Unlock className="inline h-3 w-3 mr-0.5" />{isEn ? 'Decrypt' : 'Çöz'}
                      </button>
                    )}
                    <a href={`/api/vault/file/${encodeURIComponent(f.name)}`} download={f.name} className="text-[#7bd0ff] hover:underline">
                      {isEn ? 'Download' : 'Aç/İndir'}
                    </a>
                  </div>
                </div>
              ))}
              {vaultFiles.length === 0 && (
                <div className="p-2 text-[#94a3b8]">
                  {isEn
                    ? <>No files in vault yet. Encrypt deeds, IDs, or recovery keys above (<code>.sgvault</code>) or with VeraCrypt/KeePassXC into <code>07_KISISEL_YEDEK_SIFRELI</code>.</>
                    : <>Klasörde henüz dosya yok. Tapu, kimlik ve parola yedeklerinizi yukarıdan <code>.sgvault</code> olarak şifreleyebilir veya VeraCrypt/KeePassXC ile <code>07_KISISEL_YEDEK_SIFRELI</code> dizinine kaydedebilirsiniz.</>}
                </div>
              )}
            </div>

            {/* Password Generator */}
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 space-y-2 text-xs">
              <div className="flex items-center justify-between">
                <span className="font-bold text-[#f8fafc]"><KeyRound className="inline h-3.5 w-3.5 text-[#56e5a9] mr-1" />{isEn ? 'Offline Vault / KeePassXC Password Generator' : 'Çevrimdışı VeraCrypt / KeePassXC Parola Üretici'}</span>
                <span className="font-mono text-[#7bd0ff]">{pwLen} {isEn ? 'chr' : 'krk'}</span>
              </div>
              <input type="range" min={12} max={40} value={pwLen} onChange={(e) => setPwLen(Number(e.target.value))} className="w-full accent-[#10b981]" />
              <div className="flex gap-2">
                <input readOnly value={genPw} placeholder={isEn ? 'Click Generate...' : 'Üretmek için butona basın...'} className="flex-1 rounded border border-[#334155] bg-[#111827] px-2.5 py-1.5 font-mono text-[#56e5a9]" />
                <button onClick={makePassword} className="rounded bg-[#f59e0b] px-3 py-1.5 font-bold text-[#0b1120]">{isEn ? 'Generate' : 'Üret'}</button>
              </div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-1 text-[#cbd5e1]">
              <div><b>KeePassXC:</b> <code>06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-*</code></div>
              <div><b>VeraCrypt:</b> <code>06_TASINABILIR_YAZILIMLAR/Guvenlik/VeraCrypt*</code></div>
              <div><b>SatDump ({isEn ? 'NOAA/Meteor Weather Satellite' : 'NOAA/Meteor Uydu Görüntüsü'}):</b> <code>06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Win64</code></div>
            </div>
          </div>

          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-6 flex flex-col justify-between">
            <div className="space-y-3">
              <div className="font-bold text-sm text-[#f8fafc]"><Radio className="inline h-4 w-4 text-[#f59e0b] mr-1" />{isEn ? 'Visual & Audio Morse SOS Beacon' : 'Görsel & Sesli Mors SOS İşaret Vericisi'}</div>
              <div className="flex gap-2">
                <input value={morseMsg} onChange={(e) => setMorseMsg(e.target.value)} placeholder={isEn ? 'SOS or brief code...' : 'SOS veya kısa yardım kodu...'} className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-3 py-2 font-mono text-sm text-[#f8fafc]" />
                <button onClick={playMorse} className={`rounded px-4 py-2 text-xs font-bold ${morsePlaying ? 'bg-[#dc2626] text-white' : 'bg-[#f59e0b] text-[#0b1120]'}`}>
                  {morsePlaying ? (isEn ? 'Stop' : 'Durdur') : (isEn ? 'Send (Audio+Light)' : 'Gönder (Ses+Işık)')}
                </button>
              </div>
              <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 font-mono text-base tracking-widest text-[#7bd0ff] break-all">
                {toMorseStr(morseMsg || 'SOS')}
              </div>
            </div>
            <div className={`h-44 rounded-lg border flex flex-col items-center justify-center transition ${morseLit ? 'border-white bg-white text-[#0b1120]' : 'border-[#334155] bg-[#050811] text-[#64748b]'}`}>
              <AlertTriangle className="h-10 w-10 mb-2" />
              <div className="font-mono text-xs font-bold">{morseLit ? 'SIGNAL ON (• / —)' : (isEn ? 'BEACON STANDBY' : 'İŞARET LAMBASI BEKLEMEDE')}</div>
            </div>
          </div>

          <div className="lg:col-span-12">
            <MorseAndCelestialPanel isEn={isEn} defaultMode="morse" />
          </div>
        </div>
      )}

      {tab === 'pills_barcode' && (
        <PillFinderPanel
          isEn={isEn}
          onAddStockItem={(draft) => {
            setPendingStockDraft(draft);
            selectTab('family_vault');
          }}
        />
      )}

      {tab === 'flora_fungi' && (
        <FloraFungiPanel isEn={isEn} onOpenPoisonProtocol={() => selectTab('calc_proto')} />
      )}

      {tab === 'family_vault' && (
        <FamilyHealthVault
          isEn={isEn}
          pendingStockDraft={pendingStockDraft}
          onConsumeStockDraft={() => setPendingStockDraft(null)}
        />
      )}
    </div>
  );
}
