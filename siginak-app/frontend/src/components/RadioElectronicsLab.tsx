import { useEffect, useState, type ReactNode } from 'react';
import {
  AlertTriangle, BookOpen, Calculator, Cpu, ExternalLink, FolderOpen,
  Mountain, Radio, Scale, ShieldAlert, Waves, Zap
} from 'lucide-react';
import type { PageId } from '../types';

interface RfCalcResult {
  freq_mhz: number;
  wavelength_m: number;
  quarter_wave_cm: number;
  half_wave_dipole_cm: number;
  jpole_stub_cm: number;
  lc_resonant_mhz: number | null;
  required_c_pf_for_l: number | null;
  required_l_uh_for_c: number | null;
  wheeler_coil_turns_est: number | null;
  fspl_db: number;
  rx_power_dbm: number;
  link_margin_db: number;
  link_viable: boolean;
  radio_horizon_km: number;
  lpf_cutoff_mhz: number;
  lpf_c1_c5_pf: number;
  lpf_c3_pf: number;
  lpf_l2_l4_nh: number;
  lpf_2nd_harm_atten_db: number;
  lpf_3rd_harm_atten_db: number;
}

interface RfResource {
  id: string;
  label: string;
  kind: 'local_site' | 'pdf' | 'kiwix';
  target: string;
  installed: boolean;
}

interface StaticSite {
  name: string;
  title: string;
  rel_path: string;
  url: string;
  page_count: number;
  size: number;
  category: string;
}

interface DemLosResult {
  ok: boolean;
  clear?: boolean;
  fresnel_clear_pct?: number;
  distance_km?: number;
  max_obstruction_m?: number;
  message?: string;
}

type SchematicId = 'crystal' | 'fm_rx' | 'fm_tx' | 'dipole_jpole';

const BAND_PRESETS = [
  { label: 'CB 27.185', freq: 27.185 },
  { label: 'FM 98.0', freq: 98.0 },
  { label: 'APRS 144.8', freq: 144.8 },
  { label: '2m Calling 145.5', freq: 145.5 },
  { label: 'NOAA 137.1', freq: 137.1 },
  { label: 'LoRa 433.0', freq: 433.0 },
  { label: 'PMR 446.0', freq: 446.0 },
  { label: 'LoRa EU 868', freq: 868.0 },
];

export function RadioElectronicsLab({
  isEn,
  onNavigate,
  onAskAi,
}: {
  isEn: boolean;
  onNavigate: (p: PageId) => void;
  onAskAi: (prompt: string) => void;
}) {
  // RF Parameters
  const [freqMhz, setFreqMhz] = useState(144.8);
  const [vf, setVf] = useState(0.95);
  const [indUh, setIndUh] = useState(0.10);
  const [capPf, setCapPf] = useState(26.4);
  const [coilMm, setCoilMm] = useState(6.0);
  const [distKm, setDistKm] = useState(10.0);
  const [txDbm, setTxDbm] = useState(27.0); // 500 mW
  const [txHeight, setTxHeight] = useState(10.0);
  const [rxHeight, setRxHeight] = useState(2.0);
  const [rxSensDbm, setRxSensDbm] = useState(-118.0);
  const [rf, setRf] = useState<RfCalcResult | null>(null);

  // Terrain DEM LoS
  const [lat1, setLat1] = useState(39.9255);
  const [lon1, setLon1] = useState(32.8663);
  const [lat2, setLat2] = useState(39.9850);
  const [lon2, setLon2] = useState(32.7850);
  const [demLos, setDemLos] = useState<DemLosResult | null>(null);
  const [demBusy, setDemBusy] = useState(false);

  // Schematics & Resources
  const [activeSch, setActiveSch] = useState<SchematicId>('crystal');
  const [resources, setResources] = useState<RfResource[]>([]);
  const [staticSites, setStaticSites] = useState<StaticSite[]>([]);
  const [previewSiteUrl, setPreviewSiteUrl] = useState<string | null>(null);

  useEffect(() => {
    fetch('/api/rf/atlas')
      .then((r) => r.json())
      .then((j) => {
        if (j?.ok) {
          setResources(Array.isArray(j.resources) ? j.resources : []);
          setStaticSites(Array.isArray(j.static_sites) ? j.static_sites : []);
        }
      })
      .catch(() => { });
  }, []);

  useEffect(() => {
    let active = true;
    const qs = new URLSearchParams({
      freq_mhz: String(freqMhz),
      velocity_factor: String(vf),
      inductance_uh: String(indUh),
      capacitance_pf: String(capPf),
      coil_diam_mm: String(coilMm),
      distance_km: String(distKm),
      tx_power_dbm: String(txDbm),
      tx_height_m: String(txHeight),
      rx_height_m: String(rxHeight),
      rx_sensitivity_dbm: String(rxSensDbm),
    });
    fetch(`/api/rf/calculate?${qs.toString()}`)
      .then((r) => r.json())
      .then((j) => {
        if (active && j?.ok && j?.rf) setRf(j.rf);
      })
      .catch(() => { });
    return () => { active = false; };
  }, [freqMhz, vf, indUh, capPf, coilMm, distKm, txDbm, txHeight, rxHeight, rxSensDbm]);

  const runDemLos = async () => {
    setDemBusy(true);
    try {
      const r = await fetch(`/api/dem/los?lat1=${lat1}&lon1=${lon1}&lat2=${lat2}&lon2=${lon2}&h1=${txHeight}&h2=${rxHeight}&freq_mhz=${freqMhz}`);
      const j = await r.json();
      setDemLos(j);
    } catch (e: any) {
      setDemLos({ ok: false, message: String(e?.message || e) });
    } finally {
      setDemBusy(false);
    }
  };

  const schematics: Record<SchematicId, {
    title: string;
    titleEn: string;
    band: string;
    bandEn: string;
    power: string;
    powerEn: string;
    bom: string[];
    bomEn: string[];
    notes: string;
    notesEn: string;
    svg: ReactNode;
  }> = {
    crystal: {
      title: '1. Pilli Olmayan Kristal / Diyot AM Radyo Alıcısı (Zero-Power RX)',
      titleEn: '1. Zero-Battery Crystal / Diode AM Receiver',
      band: '530–1600 kHz AM/MW & Kısa Dalga (SW)',
      bandEn: '530–1600 kHz AM/MW & Shortwave (SW)',
      power: '0 W (Pilsiz — antenden gelen RF enerjisiyle çalışır)',
      powerEn: '0 W (Battery-free — powered solely by antenna RF energy)',
      bom: ['Uzun Bakır Anten Teli (15–30 m)', 'Ferrit Çubuk + 80 sarım emaye bobin (~220 µH)', '1N34A / OA91 Germanyum Diyot (veya paslı jilet+kurşun kalem ucu)', '365 pF Değişken Kondansatör (veya folyo-kağıt)', 'Piezoelektrik Yüksek Empedans Kulaklık + İyi Topraklama'],
      bomEn: ['Long copper antenna wire (15–30 m)', 'Ferrite rod + 80 turns enameled wire (~220 µH)', '1N34A / OA91 Germanium diode (or razor blade + pencil lead)', '365 pF variable capacitor (or foil/paper capacitor)', 'High-impedance piezo earphone + earth ground stake'],
      notes: 'Elektrik ve pillerin tamamen tükendiği durumda devlet acil durum orta/kısa dalga yayınlarını tek bir germanyum diyot ve uzun tel antenle dinlemek için kullanılır.',
      notesEn: 'Operates on zero batteries solely from RF energy harvested by a long wire antenna + earth ground, tuned to emergency AM broadcasts.',
      svg: (
        <svg viewBox="0 0 420 190" className="w-full h-44 rounded bg-[#050811] border border-[#1e293b]">
          {/* Antenna & Ground */}
          <line x1="40" y1="25" x2="40" y2="55" stroke="#f59e0b" strokeWidth="2" />
          <polygon points="28,25 52,25 40,40" fill="none" stroke="#f59e0b" strokeWidth="2" />
          <text x="58" y="34" fill="#fcd34d" fontSize="10">{isEn ? 'Antenna (15-30m)' : 'Anten (15-30m)'}</text>
          <line x1="40" y1="55" x2="110" y2="55" stroke="#94a3b8" strokeWidth="2" />
          {/* L1 Coil */}
          <path d="M 110 55 q 10 12 0 24 q 10 12 0 24 q 10 12 0 24" fill="none" stroke="#38bdf8" strokeWidth="2.5" />
          <text x="72" y="96" fill="#7bd0ff" fontSize="10">L1 220µH</text>
          <line x1="110" y1="127" x2="110" y2="155" stroke="#94a3b8" strokeWidth="2" />
          {/* Variable Cap */}
          <line x1="110" y1="55" x2="165" y2="55" stroke="#94a3b8" strokeWidth="2" />
          <line x1="165" y1="55" x2="165" y2="85" stroke="#94a3b8" strokeWidth="2" />
          <line x1="152" y1="85" x2="178" y2="85" stroke="#10b981" strokeWidth="2.5" />
          <line x1="152" y1="95" x2="178" y2="95" stroke="#10b981" strokeWidth="2.5" />
          <line x1="150" y1="103" x2="180" y2="75" stroke="#10b981" strokeWidth="1.5" />
          <line x1="165" y1="95" x2="165" y2="155" stroke="#94a3b8" strokeWidth="2" />
          <text x="182" y="94" fill="#6ee7b7" fontSize="10">C1 365pF</text>
          {/* 1N34A Diode */}
          <line x1="165" y1="55" x2="230" y2="55" stroke="#94a3b8" strokeWidth="2" />
          <polygon points="230,45 230,65 250,55" fill="#f59e0b" />
          <line x1="250" y1="45" x2="250" y2="65" stroke="#f59e0b" strokeWidth="2.5" />
          <text x="218" y="38" fill="#fcd34d" fontSize="10">D1 1N34A</text>
          <line x1="250" y1="55" x2="310" y2="55" stroke="#94a3b8" strokeWidth="2" />
          {/* C2 filter + Piezo */}
          <line x1="285" y1="55" x2="285" y2="90" stroke="#94a3b8" strokeWidth="1.5" />
          <line x1="275" y1="90" x2="295" y2="90" stroke="#38bdf8" strokeWidth="2" />
          <line x1="275" y1="98" x2="295" y2="98" stroke="#38bdf8" strokeWidth="2" />
          <line x1="285" y1="98" x2="285" y2="155" stroke="#94a3b8" strokeWidth="1.5" />
          <text x="242" y="122" fill="#7bd0ff" fontSize="9">C2 1nF</text>
          {/* Earpiece */}
          <circle cx="345" cy="105" r="20" fill="none" stroke="#f8fafc" strokeWidth="2" />
          <text x="345" y="108" textAnchor="middle" fill="#f8fafc" fontSize="10">PIEZO</text>
          <line x1="310" y1="55" x2="345" y2="55" stroke="#94a3b8" strokeWidth="2" />
          <line x1="345" y1="55" x2="345" y2="85" stroke="#94a3b8" strokeWidth="2" />
          <line x1="345" y1="125" x2="345" y2="155" stroke="#94a3b8" strokeWidth="2" />
          {/* Ground bus */}
          <line x1="40" y1="155" x2="345" y2="155" stroke="#94a3b8" strokeWidth="2" />
          <line x1="165" y1="155" x2="165" y2="168" stroke="#94a3b8" strokeWidth="2" />
          <line x1="150" y1="168" x2="180" y2="168" stroke="#10b981" strokeWidth="2" />
          <line x1="156" y1="173" x2="174" y2="173" stroke="#10b981" strokeWidth="2" />
          <text x="188" y="174" fill="#6ee7b7" fontSize="10">{isEn ? 'Earth Ground (GND)' : 'Toprak (GND)'}</text>
        </svg>
      ),
    },
    fm_rx: {
      title: '2. VHF Süper-Rejeneratif FM / Hava Bandı Alıcısı (88–137 MHz RX)',
      titleEn: '2. VHF Super-Regenerative FM / Airband Receiver',
      band: '88–108 MHz FM / 118–137 MHz Airband AM (eğim detektörü)',
      bandEn: '88–108 MHz FM / 118–137 MHz Airband AM (slope detector)',
      power: '9 V Pil (~12 mA)',
      powerEn: '9 V Battery (~12 mA)',
      bom: ['Q1 BF199 / 2N3904 VHF Transistör', 'L1: 4–5 sarım 6 mm kalem üzeri 0.8 mm bakır tel (~90 nH)', 'C1: 5–30 pF trimmer + 100 pF kuplaj', 'R_quench 47 kΩ + C_quench 10 nF', 'LM386 ses yükselteç katı + 8 Ω hoparlör'],
      bomEn: ['Q1 BF199 / 2N3904 VHF transistor', 'L1: 4–5 turns on 6 mm form, 0.8 mm copper (~90 nH)', 'C1: 5–30 pF trimmer + 100 pF coupling', 'R_quench 47 kΩ + C_quench 10 nF', 'LM386 audio amp stage + 8 Ω speaker'],
      notes: 'Tek RF transistörü osilasyon sınırında çalışarak çok yüksek hassasiyet sağlar. Eğim algılama (slope detection) ile hem FM yayınları hem acil hava bandını dinler.',
      notesEn: 'Single VHF transistor operated near quench oscillation offers ultra-high sensitivity for emergency FM & airband reception.',
      svg: (
        <svg viewBox="0 0 420 190" className="w-full h-44 rounded bg-[#050811] border border-[#1e293b]">
          <rect x="25" y="40" width="95" height="90" rx="6" fill="#0b1120" stroke="#38bdf8" strokeWidth="2" />
          <text x="72" y="78" textAnchor="middle" fill="#7bd0ff" fontSize="11" fontWeight="bold">LC Tank</text>
          <text x="72" y="96" textAnchor="middle" fill="#94a3b8" fontSize="9">4.5 tur / 26pF</text>
          <line x1="120" y1="85" x2="160" y2="85" stroke="#f59e0b" strokeWidth="2" />
          <rect x="160" y="35" width="110" height="100" rx="6" fill="#0b1120" stroke="#f59e0b" strokeWidth="2" />
          <text x="215" y="75" textAnchor="middle" fill="#fcd34d" fontSize="11" fontWeight="bold">Q1 BF199</text>
          <text x="215" y="92" textAnchor="middle" fill="#94a3b8" fontSize="9">{isEn ? 'Super-Regenerative' : 'Süper-Rejeneratif'}</text>
          <text x="215" y="108" textAnchor="middle" fill="#6ee7b7" fontSize="9">Quench RC 47k/10nF</text>
          <line x1="270" y1="85" x2="310" y2="85" stroke="#10b981" strokeWidth="2" />
          <rect x="310" y="45" width="90" height="80" rx="6" fill="#0b1120" stroke="#10b981" strokeWidth="2" />
          <text x="355" y="80" textAnchor="middle" fill="#6ee7b7" fontSize="11" fontWeight="bold">LM386</text>
          <text x="355" y="98" textAnchor="middle" fill="#94a3b8" fontSize="9">{isEn ? 'Audio Out 8Ω' : 'Ses Çıkışı 8Ω'}</text>
          <text x="210" y="166" textAnchor="middle" fill="#94a3b8" fontSize="10">{isEn ? 'Antenna' : 'Anten'} (λ/4 = {rf ? rf.quarter_wave_cm : '73'} cm) → C_in 4.7pF → Tank</text>
        </svg>
      ),
    },
    fm_tx: {
      title: '3. Colpitts VHF-FM Mikro Verici + 5-Kutuplu LPF Harmonik Filtre',
      titleEn: '3. Colpitts FM Micro-Transmitter + 5-Pole LPF Harmonic Filter',
      band: '88–108 MHz (Yalnız Dummy Load / Yasal Acil Durum)',
      bandEn: '88–108 MHz (Dummy Load / Legal Emergency Only)',
      power: '3–9 V (~10–50 mW QRP)',
      powerEn: '3–9 V (~10–50 mW QRP)',
      bom: ['Q1 2N3904 / PN2222A + 2.2 µF mikrofon kuplajı', 'L1: 5 sarım 6 mm (~0.10 µH) + 27 pF rezonans', 'Geri besleme Colpitts: 4.7 pF (C-E)', 'ZORUNLU 5-Kutuplu π LPF (2f/3f havacılık bandı koruması)', '50 Ω Dummy Load (test sırasında anten yerine)'],
      bomEn: ['Q1 2N3904 / PN2222A + 2.2 µF mic coupling', 'L1: 5 turns 6 mm (~0.10 µH) + 27 pF tank', 'Colpitts feedback: 4.7 pF (C-E)', 'MANDATORY 5-Pole π LPF (aviation harmonic guard)', '50 Ω Dummy Load (use instead of antenna while testing)'],
      notes: 'LPF olmadan çalıştırılan Colpitts vericiler 108–137 MHz HAVACILIK bandında 2. ve 3. harmonik parazit üretir! Yalnızca LPF + dummy load veya ağır afet şartında meşru kurtarma amacıyla kullanın.',
      notesEn: 'Unfiltered Colpitts oscillators emit harmonics directly into Aviation 108-137 MHz! Never key without a tuned 5-pole LPF or 50-Ohm dummy load.',
      svg: (
        <svg viewBox="0 0 420 190" className="w-full h-44 rounded bg-[#050811] border border-[#1e293b]">
          <rect x="20" y="45" width="80" height="80" rx="6" fill="#0b1120" stroke="#94a3b8" strokeWidth="2" />
          <text x="60" y="82" textAnchor="middle" fill="#f8fafc" fontSize="10" fontWeight="bold">Elektret Mic</text>
          <text x="60" y="98" textAnchor="middle" fill="#94a3b8" fontSize="9">2.2µF + 10kΩ</text>
          <line x1="100" y1="85" x2="128" y2="85" stroke="#f59e0b" strokeWidth="2" />
          <rect x="128" y="40" width="110" height="90" rx="6" fill="#0b1120" stroke="#f59e0b" strokeWidth="2" />
          <text x="183" y="75" textAnchor="middle" fill="#fcd34d" fontSize="10" fontWeight="bold">Colpitts Osc Q1</text>
          <text x="183" y="92" textAnchor="middle" fill="#94a3b8" fontSize="9">L={rf?.required_l_uh_for_c ?? '0.10'}µH / C={capPf}pF</text>
          <text x="183" y="108" textAnchor="middle" fill="#38bdf8" fontSize="9">C_fb 4.7pF</text>
          <line x1="238" y1="85" x2="266" y2="85" stroke="#dc2626" strokeWidth="2" />
          <rect x="266" y="35" width="134" height="100" rx="6" fill="#0b1120" stroke="#10b981" strokeWidth="2" />
          <text x="333" y="66" textAnchor="middle" fill="#6ee7b7" fontSize="10" fontWeight="bold">{isEn ? '5-Pole LPF (50Ω)' : '5-Kutuplu LPF (50Ω)'}</text>
          <text x="333" y="84" textAnchor="middle" fill="#cbd5e1" fontSize="9">C1=C5: {rf?.lpf_c1_c5_pf ?? '16'} pF</text>
          <text x="333" y="98" textAnchor="middle" fill="#cbd5e1" fontSize="9">L2=L4: {rf?.lpf_l2_l4_nh ?? '107'} nH</text>
          <text x="333" y="114" textAnchor="middle" fill="#10b981" fontSize="9">-{rf?.lpf_2nd_harm_atten_db ?? '24'} dB @2f</text>
          <text x="210" y="164" textAnchor="middle" fill="#fca5a5" fontSize="10">{isEn ? '⚠ Test on 50 Ω Dummy Load first before connecting antenna' : '⚠ Anten yerine önce 50 Ω Dummy Load üzerinde test edin (BTK Madde 5809)'}</text>
        </svg>
      ),
    },
    dipole_jpole: {
      title: '4. RG-58 Koaksiyel "Flowerpot" Dipol & λ/4 Saha Anteni',
      titleEn: '4. RG-58 Coax Sleeve Dipole / Field Quarter-Wave Antenna',
      band: '27–868 MHz (Ayarlı)',
      bandEn: '27–868 MHz (Tuned)',
      power: 'Pasif 50 Ω Empedans Uyumlu',
      powerEn: 'Passive 50 Ω Matched Feed',
      bom: ['RG-58 veya RG-174 koaksiyel kablo', 'Dış kılıf sıyırma uzunluğu = λ/4 × VF', 'PVC boru veya ağaç dalı dikey taşıyıcı', 'Choke Balun: Besleme noktasının hemen altında 5 tur koaksiyel boğucu sarım'],
      bomEn: ['RG-58 or RG-174 coaxial cable', 'Center conductor & sleeve strip length = λ/4 × VF', 'PVC mast or vertical tree limb support', 'Choke Balun: 5 turns of coax directly below feedpoint'],
      notes: 'Lehimsiz saha yapımı için en pratik antendir: Koaksiyel kablonun orta iletkenini yukarı λ/4 uzunluğunda açın, örme dış blendajı geriye kendi kılıfı üzerine kıvırın.',
      notesEn: 'Easiest solderless field antenna: strip λ/4·VF of center conductor upward and fold/sleeve braid downward, choked with 5 coax turns.',
      svg: (
        <svg viewBox="0 0 420 190" className="w-full h-44 rounded bg-[#050811] border border-[#1e293b]">
          <line x1="210" y1="20" x2="210" y2="85" stroke="#f59e0b" strokeWidth="4" />
          <text x="224" y="56" fill="#fcd34d" fontSize="10">{isEn ? 'Upper Whip (Center):' : 'Üst Işıyan (Merkez Tel):'} {rf?.quarter_wave_cm ?? '49.2'} cm</text>
          <line x1="210" y1="90" x2="210" y2="150" stroke="#38bdf8" strokeWidth="7" />
          <text x="224" y="122" fill="#7bd0ff" fontSize="10">{isEn ? 'Lower Sleeve / Radial:' : 'Alt Kol / Radial:'} {rf?.quarter_wave_cm ?? '49.2'} cm</text>
          <circle cx="210" cy="162" r="10" fill="none" stroke="#10b981" strokeWidth="2.5" />
          <text x="228" y="166" fill="#6ee7b7" fontSize="10">{isEn ? 'RF Choke (5 turns RG-58) → Radio/SDR' : 'RF Choke (5 tur RG-58) → Telsize / SDR'}</text>
          <text x="45" y="92" fill="#94a3b8" fontSize="10">{isEn ? 'Total Dipole:' : 'Toplam Dipol:'}</text>
          <text x="45" y="108" fill="#f8fafc" fontSize="11" fontWeight="bold">{rf?.half_wave_dipole_cm ?? '98.3'} cm</text>
        </svg>
      ),
    },
  };

  const curSch = schematics[activeSch];

  return (
    <div className="space-y-4">
      {/* Legal & BTK Safety Notice */}
      <div className="rounded-lg border border-[#dc2626]/60 bg-[#dc2626]/10 p-3 text-xs text-[#fecaca] flex items-start gap-2.5">
        <Scale className="h-5 w-5 text-[#f87171] shrink-0 mt-0.5" />
        <div>
          <span className="font-bold text-white">
            {isEn ? 'LEGAL & AVIATION SPECTRUM WARNING (Law 5809 / BTK): ' : 'BTK & 5809 SAYILI KANUN UYARISI: '}
          </span>
          {isEn
            ? 'Unlicensed RF transmission outside license-free ISM/PMR446 (0.5W fixed antenna) bands and interfering with Aviation (108–137 MHz), Maritime, or Emergency services is strictly prohibited in peacetime. Always test transmitters into a 50 Ω dummy load + 5-pole LPF; use active field transmission only under imminent threat to life when all telecom infrastructure is dead.'
            : 'Türkiye’de PMR446 (0.5W sabit anten) ve lisanssız ISM bantları dışında ruhsatsız yayın yapmak ve özellikle Havacılık (108–137 MHz), Denizcilik veya 112/AFAD bantlarına harmonik parazit basmak yasaktır. Verici devrelerini testte daima 50 Ω dummy load + LPF ile kullanın; sahada verici kullanımı yalnızca tüm altyapının çöktüğü ve hayati tehlikenin bulunduğu gerçek afet zorunluluğu halleri için dokümante edilmiştir.'}
        </div>
      </div>

      {/* RF Engineering Calculators */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
            <Calculator className="h-4 w-4 text-[#f59e0b]" />
            <span>{isEn ? 'Interactive RF Engineering Lab (λ/4 Antenna, LC Resonance, FSPL, LPF)' : 'Etkileşimli RF Saha Laboratuvarı (λ/4 Anten, LC Rezonans, FSPL, LPF)'}</span>
          </div>
          <div className="flex flex-wrap gap-1">
            {BAND_PRESETS.map((b) => (
              <button
                key={b.label}
                onClick={() => setFreqMhz(b.freq)}
                className={`rounded border px-2 py-0.5 text-[11px] font-mono ${Math.abs(freqMhz - b.freq) < 0.05 ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120] font-bold' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
              >
                {b.label}
              </button>
            ))}
          </div>
        </div>

        {/* Input grid */}
        <div className="grid gap-2 sm:grid-cols-5 text-xs">
          <label className="text-[#94a3b8]">
            {isEn ? 'Frequency (MHz)' : 'Frekans (MHz)'}
            <input type="number" step="0.1" value={freqMhz} onChange={(e) => setFreqMhz(Number(e.target.value) || 144.8)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Velocity Factor' : 'Hız Faktörü (VF)'}
            <input type="number" step="0.01" min="0.5" max="1" value={vf} onChange={(e) => setVf(Number(e.target.value) || 0.95)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Inductance L (µH)' : 'Bobin L (µH)'}
            <input type="number" step="0.01" value={indUh} onChange={(e) => setIndUh(Number(e.target.value) || 0.1)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Capacitance C (pF)' : 'Kondansatör C (pF)'}
            <input type="number" step="0.5" value={capPf} onChange={(e) => setCapPf(Number(e.target.value) || 26.4)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Distance (km)' : 'Mesafe (km)'}
            <input type="number" step="0.5" value={distKm} onChange={(e) => setDistKm(Number(e.target.value) || 10)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
        </div>

        <div className="grid gap-2 sm:grid-cols-4 text-xs">
          <label className="text-[#94a3b8]">
            {isEn ? 'TX Power (dBm)' : 'TX Güç (dBm)'}
            <input type="number" step="1" value={txDbm} onChange={(e) => setTxDbm(Number(e.target.value) || 20)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'TX Height (m)' : 'TX Anten Yüks. (m)'}
            <input type="number" step="1" value={txHeight} onChange={(e) => setTxHeight(Number(e.target.value) || 2)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'RX Height (m)' : 'RX Anten Yüks. (m)'}
            <input type="number" step="1" value={rxHeight} onChange={(e) => setRxHeight(Number(e.target.value) || 2)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
          <label className="text-[#94a3b8]">
            {isEn ? 'Coil Diameter (mm)' : 'Bobin Çapı (mm)'}
            <input type="number" step="0.5" value={coilMm} onChange={(e) => setCoilMm(Number(e.target.value) || 6)} className="mt-0.5 w-full rounded border border-[#334155] bg-[#0b1120] px-2 py-1 font-mono text-[#f8fafc]" />
          </label>
        </div>

        {/* Computed cards */}
        {rf && (
          <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4 text-xs">
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1">
              <div className="font-bold text-[#fcd34d]"><Radio className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Antenna Cuts' : 'Anten Kesim Boyları'}</div>
              <div className="font-mono text-[#f8fafc]">λ = {rf.wavelength_m} m</div>
              <div className="font-mono text-[#7bd0ff]">λ/4 Monopol: <b>{rf.quarter_wave_cm} cm</b></div>
              <div className="font-mono text-[#cbd5e1]">λ/2 Dipol: {rf.half_wave_dipole_cm} cm</div>
              <div className="font-mono text-[#94a3b8]">J-Pole Stub: {rf.jpole_stub_cm} cm</div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1">
              <div className="font-bold text-[#7bd0ff]"><Waves className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'LC Tank & Winding' : 'LC Rezonans & Sarım'}</div>
              <div className="font-mono text-[#f8fafc]">f₀ = <b>{rf.lc_resonant_mhz ?? '—'} MHz</b></div>
              <div className="font-mono text-[#cbd5e1]">@ {freqMhz} MHz → C = {rf.required_c_pf_for_l ?? '—'} pF</div>
              <div className="font-mono text-[#cbd5e1]">@ {freqMhz} MHz → L = {rf.required_l_uh_for_c ?? '—'} µH</div>
              <div className="font-mono text-[#6ee7b7]">~{rf.wheeler_coil_turns_est ?? '—'} {isEn ? 'turns' : 'tur'} ({coilMm}mm {isEn ? 'form' : 'form'})</div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1">
              <div className="font-bold text-[#6ee7b7]"><Zap className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'FSPL & Radio Horizon' : 'FSPL & Radyo Ufku'}</div>
              <div className="font-mono text-[#f8fafc]">FSPL: <b>{rf.fspl_db} dB</b></div>
              <div className="font-mono text-[#cbd5e1]">RX: {rf.rx_power_dbm} dBm (Marj: {rf.link_margin_db} dB)</div>
              <div className={`font-mono font-bold ${rf.link_viable ? 'text-[#10b981]' : 'text-[#f87171]'}`}>
                {rf.link_viable ? (isEn ? 'LINK VIABLE' : 'BAĞLANTI MÜMKÜN') : (isEn ? 'WEAK / NO LINK' : 'ZAYIF / KESİK HAT')}
              </div>
              <div className="font-mono text-[#94a3b8]">{isEn ? 'Horizon:' : 'Radyo Ufku:'} {rf.radio_horizon_km} km</div>
            </div>

            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1">
              <div className="font-bold text-[#fca5a5]"><ShieldAlert className="inline h-3.5 w-3.5 mr-1" />{isEn ? '5-Pole Pi LPF (50Ω)' : '5-Kutuplu Pi LPF (50Ω)'}</div>
              <div className="font-mono text-[#f8fafc]">fc = {rf.lpf_cutoff_mhz} MHz</div>
              <div className="font-mono text-[#cbd5e1]">C1=C5: {rf.lpf_c1_c5_pf} pF · C3: {rf.lpf_c3_pf} pF</div>
              <div className="font-mono text-[#cbd5e1]">L2=L4: {rf.lpf_l2_l4_nh} nH</div>
              <div className="font-mono text-[#6ee7b7]">2f: -{rf.lpf_2nd_harm_atten_db} dB · 3f: -{rf.lpf_3rd_harm_atten_db} dB</div>
            </div>
          </div>
        )}

        {/* DEM Line-of-Sight Terrain Check */}
        <div className="rounded border border-[#1e293b] bg-[#050811] p-3 space-y-2 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-bold text-[#7bd0ff]"><Mountain className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'DEM Terrain Line-of-Sight (LoS + 60% Fresnel Zone)' : 'DEM Arazi Görüş Hattı Analizi (Tepe Engel & Fresnel Kontrolü)'}</span>
            <button onClick={runDemLos} disabled={demBusy} className="rounded bg-[#0284c7] px-3 py-1 font-bold text-white disabled:opacity-60">
              {demBusy ? '...' : (isEn ? 'Run Terrain LoS' : 'Arazi Görüş Hattı Hesapla')}
            </button>
          </div>
          <div className="grid gap-2 sm:grid-cols-4 font-mono">
            <input type="number" step="0.001" value={lat1} onChange={(e) => setLat1(Number(e.target.value) || 0)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#f8fafc]" title="TX Lat" />
            <input type="number" step="0.001" value={lon1} onChange={(e) => setLon1(Number(e.target.value) || 0)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#f8fafc]" title="TX Lon" />
            <input type="number" step="0.001" value={lat2} onChange={(e) => setLat2(Number(e.target.value) || 0)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#f8fafc]" title="RX Lat" />
            <input type="number" step="0.001" value={lon2} onChange={(e) => setLon2(Number(e.target.value) || 0)} className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#f8fafc]" title="RX Lon" />
          </div>
          {demLos && (
            <div className="font-mono text-[11px] text-[#cbd5e1]">
              {demLos.ok
                ? `${demLos.clear ? (isEn ? '✅ CLEAR' : '✅ AÇIK / CLEAR') : (isEn ? '⛔ BLOCKED' : '⛔ ENGELLİ / BLOCKED')} · ${isEn ? 'Distance:' : 'Mesafe:'} ${demLos.distance_km ?? '?'} km · Fresnel: ${demLos.fresnel_clear_pct ?? '?'}% ${demLos.max_obstruction_m ? `(${isEn ? 'Max peak:' : 'Maks engel:'} ${demLos.max_obstruction_m}m)` : ''}`
                : (demLos.message || (isEn ? 'DEM HGT elevation tiles not mounted on USB.' : 'USB üzerinde DEM/HGT yükseklik haritası henüz yok (Kurulumdan eklenebilir).'))}
            </div>
          )}
        </div>
      </div>

      {/* Circuit Schematics Atlas */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
            <Cpu className="h-4 w-4 text-[#7bd0ff]" />
            <span>{isEn ? 'Emergency Radio & FM TX/RX Circuit Atlas' : 'Acil Radyo, Kristal Alıcı & FM TX/RX Devre Şemaları Atlası'}</span>
          </div>
          <div className="flex flex-wrap gap-1.5 text-xs font-semibold">
            {([
              ['crystal', isEn ? 'Crystal AM RX' : '1. Kristal AM Alıcı'],
              ['fm_rx', isEn ? 'VHF FM RX' : '2. VHF FM Alıcı'],
              ['fm_tx', isEn ? 'Colpitts FM TX+LPF' : '3. FM Verici+LPF'],
              ['dipole_jpole', isEn ? 'RG-58 Dipole' : '4. RG-58 Anten'],
            ] as const).map(([id, lbl]) => (
              <button
                key={id}
                onClick={() => setActiveSch(id)}
                className={`rounded border px-2.5 py-1 ${activeSch === id ? 'border-[#7bd0ff] bg-[#7bd0ff] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        <div className="grid gap-3 lg:grid-cols-12">
          <div className="lg:col-span-7 space-y-2">
            <div className="font-bold text-xs text-[#f8fafc]">{isEn ? curSch.titleEn : curSch.title}</div>
            {curSch.svg}
            <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs text-[#cbd5e1]">
              <AlertTriangle className="inline h-3.5 w-3.5 text-[#f59e0b] mr-1" />
              {isEn ? curSch.notesEn : curSch.notes}
            </div>
          </div>
          <div className="lg:col-span-5 rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-2">
            <div><span className="text-[#94a3b8]">{isEn ? 'Band:' : 'Bant:'}</span> <b className="text-[#7bd0ff]">{isEn ? curSch.bandEn : curSch.band}</b></div>
            <div><span className="text-[#94a3b8]">{isEn ? 'Supply:' : 'Güç:'}</span> <b className="text-[#6ee7b7]">{isEn ? curSch.powerEn : curSch.power}</b></div>
            <div className="font-bold text-[#fcd34d] pt-1">{isEn ? 'Bill of Materials / Field Parts:' : 'Malzeme & Saha Parça Listesi:'}</div>
            <ul className="list-disc pl-4 space-y-1 text-[#cbd5e1]">
              {(isEn ? curSch.bomEn : curSch.bom).map((b) => <li key={b}>{b}</li>)}
            </ul>
            <button
              onClick={() => onAskAi(isEn
                ? `Explain step-by-step how to wind the coil, tune and safely test "${curSch.titleEn}" using salvage radio/TV parts at ${freqMhz} MHz.`
                : `Hurda radyo/TV parçalarıyla "${curSch.title}" devresini ${freqMhz} MHz için nasıl sarıp güvenli şekilde ayarlayabileceğimi adım adım anlat.`)}
              className="mt-2 w-full rounded bg-[#1e293b] border border-[#334155] px-3 py-1.5 font-semibold text-[#7bd0ff] hover:border-[#7bd0ff]"
            >
              {isEn ? 'Ask Offline AI: Troubleshoot & Winding Guide' : 'Çevrimdışı Yapay Zekaya Sor (Bobin & Ayar Rehberi)'}
            </button>
          </div>
        </div>
      </div>

      {/* Offline Electronics Sites (/local-site/*), PDFs & Kiwix */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
        <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
          <BookOpen className="h-4 w-4 text-[#10b981]" />
          <span>{isEn ? 'Offline Electronics Websites (/local-site/*), Manuals & ZIM Archives' : 'İndirilen Elektronik Siteleri (/local-site/*), PDF El Kitapları & Kiwix ZIM Arşivi'}</span>
        </div>

        <div className="grid gap-2 md:grid-cols-2 lg:grid-cols-3 text-xs">
          {resources.map((res) => (
            <div key={res.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 flex flex-col justify-between gap-2">
              <div>
                <div className="font-semibold text-[#f8fafc]">{res.label}</div>
                <div className="font-mono text-[10px] text-[#64748b] truncate">{res.target}</div>
              </div>
              <div className="flex items-center justify-between">
                <span className={`rounded px-1.5 py-0.5 text-[10px] font-bold ${res.installed ? 'bg-[#10b981]/20 text-[#6ee7b7]' : 'bg-[#334155] text-[#94a3b8]'}`}>
                  {res.installed ? (isEn ? 'ON DISK' : 'DİSKTE HAZIR') : (isEn ? 'CATALOG (SETUP)' : 'KURULUMDA İNDİR')}
                </span>
                {res.kind === 'local_site' && res.installed && (
                  <button
                    onClick={() => setPreviewSiteUrl(res.target)}
                    className="rounded bg-[#0284c7] px-2 py-1 font-bold text-white"
                  >
                    <FolderOpen className="inline h-3 w-3 mr-1" />{isEn ? 'Open Site' : 'Siteyi Aç'}
                  </button>
                )}
                {res.kind === 'pdf' && (
                  <button onClick={() => onNavigate('pdf')} className="rounded border border-[#334155] px-2 py-1 text-[#cbd5e1] hover:border-[#f59e0b]">
                    PDF →
                  </button>
                )}
                {res.kind === 'kiwix' && (
                  <button onClick={() => onNavigate('search_kiwix')} className="rounded border border-[#334155] px-2 py-1 text-[#7bd0ff] hover:border-[#7bd0ff]">
                    Kiwix →
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>

        {staticSites.length > 0 && (
          <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 text-xs space-y-1.5">
            <div className="font-bold text-[#94a3b8]">{isEn ? 'Detected /local-site/ Packages on Disk:' : 'Diskte Algılanan /local-site/ Çevrimdışı Siteler:'}</div>
            <div className="flex flex-wrap gap-1.5">
              {staticSites.map((s) => (
                <button
                  key={s.url}
                  onClick={() => setPreviewSiteUrl(s.url)}
                  className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1 text-[#7bd0ff] hover:border-[#7bd0ff]"
                >
                  {s.title || s.name} ({s.page_count}p)
                </button>
              ))}
            </div>
          </div>
        )}

        {previewSiteUrl && (
          <div className="rounded-lg border border-[#7bd0ff]/50 bg-[#050811] overflow-hidden">
            <div className="flex items-center justify-between border-b border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs">
              <span className="font-mono text-[#7bd0ff] truncate">{previewSiteUrl}</span>
              <div className="flex items-center gap-2">
                <a href={previewSiteUrl} target="_blank" rel="noreferrer" className="text-[#cbd5e1] hover:text-white">
                  <ExternalLink className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'New Tab' : 'Yeni Sekme'}
                </a>
                <button onClick={() => setPreviewSiteUrl(null)} className="rounded bg-[#334155] px-2 py-0.5 text-white">✕</button>
              </div>
            </div>
            <iframe
              src={previewSiteUrl}
              sandbox="allow-scripts allow-same-origin"
              title="Offline Electronics Static Site"
              className="h-[460px] w-full border-0 bg-white"
            />
          </div>
        )}
      </div>
    </div>
  );
}
