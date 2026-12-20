import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle, Backpack, Ban, Check, CheckCircle2, Clock, Compass, Cpu,
  Download, Droplets, Flame, HeartPulse, LifeBuoy, Package, Printer, Radio, RotateCcw, ShieldAlert, Waves
} from 'lucide-react';
import { useLang } from '../i18n';
import { RadioElectronicsLab } from '../components/RadioElectronicsLab';
import { SdrAprsIcsPanel } from '../components/SdrAprsIcsPanel';
import { ShelterLogisticsPanel } from '../components/ShelterLogisticsPanel';
import {
  EARTHQUAKE_SCENARIOS,
  FIELD_TACTICS,
  FIRE_CLASSES,
  GO_BAG_ITEMS,
  POST_TIMELINES,
  RESCUE_STEPS,
} from '../data/disasterProtocols';
import type { PageId } from '../types';

export type DisasterTab = 'quake' | 'fire' | 'flood' | 'gobag' | 'post' | 'tactics' | 'logistics' | 'sdr' | 'rf_lab';

export function DisasterOpsStudio({
  initialTab,
  standaloneTab,
  onNavigate,
  onAskAi,
  onOpenMapPin,
  onTabChange,
}: {
  initialTab?: { tab: DisasterTab; nonce: number } | null;
  standaloneTab?: DisasterTab;
  onNavigate: (p: PageId) => void;
  onAskAi: (prompt: string) => void;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
  onTabChange?: (tab: DisasterTab) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [tab, setTab] = useState<DisasterTab>(() => standaloneTab || initialTab?.tab || 'quake');

  const selectTab = (next: DisasterTab) => {
    setTab(next);
    onTabChange?.(next);
  };

  useEffect(() => {
    if (standaloneTab) {
      setTab(standaloneTab);
      return;
    }
    if (initialTab?.tab) setTab(initialTab.tab);
  }, [initialTab, standaloneTab]);
  const [qScene, setQScene] = useState<'indoor' | 'outdoor' | 'vehicle'>('indoor');
  const [postKind, setPostKind] = useState<'quake' | 'fire' | 'flood'>('quake');

  // Interactive Go-Bag builder state
  const [people, setPeople] = useState(2);
  const [days, setDays] = useState(3);
  const [hasBaby, setHasBaby] = useState(false);
  const [hasMed, setHasMed] = useState(true);
  const [hasPet, setHasPet] = useState(false);
  const [bagFilter, setBagFilter] = useState<string>('all');
  const [bagChecked, setBagChecked] = useState<Set<string>>(() => {
    try {
      const saved = localStorage.getItem('siginak_gobag_checked');
      return saved ? new Set(JSON.parse(saved)) : new Set();
    } catch {
      return new Set();
    }
  });

  useEffect(() => {
    fetch('/api/disk-state')
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => {
        if (j && Array.isArray(j.gobag_checks) && j.gobag_checks.length) {
          setBagChecked(new Set(j.gobag_checks));
          try { localStorage.setItem('siginak_gobag_checked', JSON.stringify(j.gobag_checks)); } catch {}
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    const arr = Array.from(bagChecked);
    try {
      localStorage.setItem('siginak_gobag_checked', JSON.stringify(arr));
    } catch {}
    const t = setTimeout(() => {
      fetch('/api/disk-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ create_marker: false, gobag_checks: arr }),
      }).catch(() => {});
    }, 350);
    return () => clearTimeout(t);
  }, [bagChecked]);

  const activeBagItems = useMemo(() => {
    return GO_BAG_ITEMS.filter((it) => {
      if (it.requiresBaby && !hasBaby) return false;
      if (it.requiresPet && !hasPet) return false;
      if (it.requiresMed && !hasMed) return false;
      if (bagFilter !== 'all' && it.cat !== bagFilter) return false;
      return true;
    }).map((it) => {
      let qty = it.fixedQty ?? 1;
      if (it.perPersonPerDay) qty = Math.ceil(it.perPersonPerDay * people * days);
      else if (it.perPersonFixed) qty = Math.ceil(it.perPersonFixed * people);
      return { ...it, qty };
    });
  }, [people, days, hasBaby, hasMed, hasPet, bagFilter]);

  const allNeededIds = useMemo(() => {
    return GO_BAG_ITEMS.filter((it) => {
      if (it.requiresBaby && !hasBaby) return false;
      if (it.requiresPet && !hasPet) return false;
      if (it.requiresMed && !hasMed) return false;
      return true;
    }).map((i) => i.id);
  }, [hasBaby, hasMed, hasPet]);

  const bagDoneCount = allNeededIds.filter((id) => bagChecked.has(id)).length;
  const bagPct = allNeededIds.length > 0 ? Math.round((bagDoneCount / allNeededIds.length) * 100) : 0;
  const totalWaterLiters = Math.ceil(3.5 * people * days);
  const estWeightKg = activeBagItems
    .reduce((acc, i) => acc + (i.id === 'gb_water' ? totalWaterLiters : i.weightKg * i.qty), 0)
    .toFixed(1);

  const exportBagList = () => {
    const lines = [
      isEn
        ? `SHELTER PORTAL — ${people} People / ${days} Days Go-Bag Checklist`
        : `SIĞINAK PORTAL — ${people} Kişi / ${days} Gün Acil Çanta Kontrol Listesi`,
      isEn
        ? `Readiness: ${bagPct}% (${bagDoneCount}/${allNeededIds.length})`
        : `Hazırlık: %${bagPct} (${bagDoneCount}/${allNeededIds.length})`,
      '='.repeat(60),
      ...activeBagItems.map((it) => {
        const mark = bagChecked.has(it.id) ? '[x]' : '[ ]';
        const nm = isEn ? it.nameEn : it.nameTr;
        const unit = isEn ? it.unitEn : it.unitTr;
        return `${mark} ${nm} — ${it.qty} ${unit} (${it.priority})\n    ${isEn ? 'Note' : 'Not'}: ${isEn ? it.whyEn : it.whyTr}`;
      }),
    ];
    const url = URL.createObjectURL(new Blob([lines.join('\n')], { type: 'text/plain;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = isEn ? `go-bag-${people}p-${days}d.txt` : `acil-canta-${people}kisi-${days}gun.txt`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  const sceneData = (isEn ? EARTHQUAKE_SCENARIOS.en : EARTHQUAKE_SCENARIOS.tr)[qScene];
  const rescueList = isEn ? RESCUE_STEPS.en : RESCUE_STEPS.tr;
  const timelines = isEn ? POST_TIMELINES.en : POST_TIMELINES.tr;

  return (
    <div className="space-y-4">
      {/* Hero Banner */}
      <div className="tactical-panel rounded-xl p-4 sm:p-5 flex flex-wrap items-center justify-between gap-4 border-l-4 border-l-[#f59e0b]">
        <div className="space-y-1 max-w-2xl">
          <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#f59e0b]">
            {standaloneTab === 'sdr' ? <Radio className="h-4 w-4" /> : standaloneTab === 'rf_lab' ? <Cpu className="h-4 w-4" /> : <ShieldAlert className="h-4 w-4" />}
            <span>
              {standaloneTab === 'sdr'
                ? (isEn ? 'EMERGENCY RADIO • APRS • WINLINK ICS-213 • SATDUMP' : 'ACİL RADYO • SDR • DİREWOLF APRS • SATDUMP • ICS-213')
                : standaloneTab === 'rf_lab'
                  ? (isEn ? 'FM CIRCUIT ATLAS • ANTENNA / LC / FSPL RF LAB' : 'FM DEVRE ATLASI • ANTEN & RF SAHA HESAPLAYICI')
                  : (isEn ? 'AFAD • INSARAG • NFPA FIELD FIELDBOOK' : 'AFAD • INSARAG • NFPA SAHA MÜDAHALE REHBERİ')}
            </span>
          </div>
          <h1 className="text-lg font-bold text-[#f8fafc] tracking-tight">
            {standaloneTab === 'sdr'
              ? (isEn ? 'Emergency Radio, SDR Spectrum, APRS Pins & Weather Fax' : 'Radyo, SDR Şelalesi, APRS Harita Pinleri & ICS-213 İstasyonu')
              : standaloneTab === 'rf_lab'
                ? (isEn ? 'FM Circuits, Quarter-Wave Antenna, Tank LC & Line-of-Sight Lab' : 'FM Verici/Alıcı Devreleri, Anten Boyu & RF Görüş Hattı Labı')
                : (isEn
                    ? 'Disaster Response, Structural Rescue, Fire & 72h Go-Bag Command'
                    : 'Deprem, Yangın, Sel Müdahale, Enkaz Kurtarma & Acil Çanta Merkezi')}
          </h1>
          <p className="text-xs text-[#94a3b8]">
            {standaloneTab === 'sdr'
              ? (isEn
                  ? 'Decode Direwolf APRS packets onto offline maps, inspect SatDump weather overlays, and draft structured ICS-213 Winlink messages.'
                  : 'Direwolf APRS istasyonlarını çevrimdışı haritada görün, SatDump uydu katmanlarını inceleyin ve Winlink ICS-213 acil mesajı oluşturun.')
              : standaloneTab === 'rf_lab'
                ? (isEn
                    ? 'Calculate quarter-wave antennas, coaxial filters, free-space path loss and browse offline electronic repair circuits.'
                    : 'λ/4 anten boyu, LC tank rezonansı, 5-kutuplu LPF ve çevrimdışı elektronik tamir kaynaklarını inceleyin.')
                : (isEn
                    ? 'Step-by-step life-saving protocols for earthquake survival, urban rubble extraction, burning gas cylinders, flash floods, and dynamic 72-hour bag planning.'
                    : 'Deprem anı yaşam üçgeni, yıkılan binadan insan kurtarma (Crush Sendromu uyarısı), yanan tüp/yağ söndürme, sel aracı kurtuluşu ve kişi sayısına özel acil çanta.')}
          </p>
        </div>
        {!standaloneTab && (
          <div className="flex flex-wrap gap-1.5 border-t border-[#1e293b] pt-2.5">
            {([
              ['quake', isEn ? '1. Quake & USAR' : '1. Deprem & Enkaz', AlertTriangle],
              ['fire', isEn ? '2. Fire & LPG' : '2. Yangın & Tüp', Flame],
              ['flood', isEn ? '3. Flood & Car' : '3. Sel & Araç', Waves],
              ['gobag', isEn ? '4. 72h Go-Bag' : '4. 72s Acil Çanta', Backpack],
              ['post', isEn ? '5. Post-Quake' : '5. Afet Sonrası', Compass],
              ['tactics', isEn ? '6. Field Tactics' : '6. Orman & Saha', ShieldAlert],
              ['logistics', isEn ? '7. Rations & Power' : '7. Erzak & PİL', Package],
              ['sdr', isEn ? '8. SDR & ICS-213' : '8. Radyo & SDR', Radio],
              ['rf_lab', isEn ? '9. FM & RF Lab' : '9. FM Devre Labı', Cpu],
            ] as const).map(([id, label, Icon]) => (
              <button
                key={id}
                onClick={() => selectTab(id)}
                className={`flex items-center gap-1.5 whitespace-nowrap rounded-md border px-2.5 py-1.5 text-xs font-semibold transition ${
                  tab === id
                    ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120] shadow-md shadow-[#f59e0b]/20'
                    : 'border-[#334155]/80 bg-[#0a1020] text-[#cbd5e1] hover:border-[#38bdf8] hover:text-[#f8fafc]'
                }`}
              >
                <Icon className="h-3.5 w-3.5 shrink-0" />
                <span>{label}</span>
              </button>
            ))}
          </div>
        )}
      </div>

      {/* TAB 1: EARTHQUAKE + URBAN SEARCH & RESCUE */}
      {tab === 'quake' && (
        <div className="space-y-4">
          {/* Scene Switcher */}
          <div className="tactical-panel rounded-xl p-4 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-3">
              <div>
                <h2 className="text-sm font-bold text-[#f8fafc]">
                  {isEn ? 'Phase A: During the Shaking (First Golden Seconds)' : 'Aşama A: Deprem Sarsıntısı Anında Ne Yapılmalı?'}
                </h2>
                <p className="text-xs text-[#94a3b8]">
                  {isEn ? 'Select your exact environment:' : 'Bulunduğunuz ortama göre seçin:'}
                </p>
              </div>
              <div className="flex gap-1.5">
                {(['indoor', 'outdoor', 'vehicle'] as const).map((sc) => (
                  <button
                    key={sc}
                    onClick={() => setQScene(sc)}
                    className={`rounded-md border px-3 py-1.5 text-xs font-bold ${
                      qScene === sc ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#070b16] text-[#94a3b8]'
                    }`}
                  >
                    {(isEn ? EARTHQUAKE_SCENARIOS.en : EARTHQUAKE_SCENARIOS.tr)[sc].label}
                  </button>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
              <div className="space-y-2.5 lg:col-span-7">
                {sceneData.steps.map((st, idx) => (
                  <div
                    key={idx}
                    className={`rounded-lg border p-3.5 space-y-1 ${
                      st.critical ? 'border-[#f59e0b]/60 bg-[#f59e0b]/10' : 'border-[#1e293b] bg-[#070b16]'
                    }`}
                  >
                    <div className="flex items-center gap-2 text-xs font-bold text-[#f8fafc]">
                      <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[#f59e0b] text-[#0b1120] font-mono text-[11px]">
                        {idx + 1}
                      </span>
                      <span>{st.title}</span>
                    </div>
                    <p className="text-xs leading-relaxed text-[#cbd5e1] pl-7">{st.detail}</p>
                  </div>
                ))}
              </div>

              <div className="rounded-lg border border-[#ef4444]/40 bg-[#450a0a]/25 p-4 space-y-2.5 lg:col-span-5">
                <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-[#fca5a5]">
                  <Ban className="h-4 w-4 text-[#ef4444]" />
                  <span>{isEn ? 'FATAL MISTAKES — NEVER DO THESE' : 'KESİN YASAKLAR — ASLA YAPMA!'}</span>
                </div>
                <ul className="space-y-2 text-xs text-[#fecaca]">
                  {sceneData.donts.map((d, idx) => (
                    <li key={idx} className="flex items-start gap-2 rounded bg-[#070b16]/60 p-2 border border-[#ef4444]/20">
                      <span className="font-mono font-bold text-[#ef4444]">✕</span>
                      <span className="leading-relaxed">{d}</span>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          </div>

          {/* Rescue from collapsed structure */}
          <div className="tactical-panel rounded-xl p-4 space-y-3 border-t-2 border-t-[#ef4444]">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-sm font-bold text-[#f8fafc]">
                  {isEn ? 'Phase B: Collapsed Building Rescue (INSARAG Light USAR)' : 'Aşama B: Yıkılan Binadan İnsan Kurtarma & Enkaz Altı Müdahalesi'}
                </h2>
                <p className="text-xs text-[#94a3b8]">
                  {isEn
                    ? 'Hasty digging causes secondary collapses and fatal Crush Syndrome. Follow exact sequence:'
                    : 'Bilinçsizce moloz çekmek ikincil çökmeye ve Ezilme Sendromu ölümüne yol açar. Sırayı kesinlikle koruyun:'}
                </p>
              </div>
              <button
                onClick={() => onAskAi(isEn ? 'Detailed USAR protocol for trapped victim with crush syndrome risk' : 'Enkaz altında sıkışmış yaralıda Crush Sendromu ve kurtarma prosedürü')}
                className="rounded-md border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
              >
                🤖 {isEn ? 'Ask Local AI Rescue Specialist' : 'Yerel AI Kurtarma Uzmanına Sor'}
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
              {rescueList.map((r, i) => (
                <div key={i} className="rounded-lg border border-[#334155] bg-[#070b16] p-3.5 flex flex-col justify-between space-y-2">
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-bold text-[#ffc174]">{r.phase}</span>
                      <span className="rounded bg-[#1e293b] px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#7bd0ff]">{r.badge}</span>
                    </div>
                    <p className="text-xs leading-relaxed text-[#cbd5e1]">{r.detail}</p>
                  </div>
                  {r.warn && (
                    <div className="rounded border-l-2 border-[#ef4444] bg-[#7f1d1d]/25 px-2.5 py-1.5 text-[11px] text-[#fecaca]">
                      ⚠ {r.warn}
                    </div>
                  )}
                </div>
              ))}
            </div>

            {/* Trapped inside rubble box */}
            <div className="rounded-lg border border-[#38bdf8]/40 bg-[#0c1e36]/50 p-3.5 text-xs space-y-1.5">
              <div className="font-bold text-[#7bd0ff]">
                {isEn ? 'If YOU are trapped under rubble:' : 'SİZ Enkaz Altında Kaldıysanız:'}
              </div>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4 text-[#e2e8f0]">
                <div>• <b>{isEn ? 'Mask Dust:' : 'Tozu Süz:'}</b> {isEn ? 'Cover mouth/nose with shirt.' : 'Tişört/kumaşla ağzı-burnu ört.'}</div>
                <div>• <b>{isEn ? 'Knock 3x SOS:' : 'Bağırma, 3 Kez Vur:'}</b> {isEn ? 'Tap pipes/wall in groups of 3.' : 'Boru/duvara taşla 3’lü ritim vur (oksijen korur).'}</div>
                <div>• <b>{isEn ? 'Zero Flames:' : 'Ateş Yakma:'}</b> {isEn ? 'Never light matches; gas may leak.' : 'Gaz kaçağı olabilir; yalnızca LED fener/telefon ekranı kullan.'}</div>
                <div>• <b>{isEn ? 'Circulate:' : 'Kan Dolaşımı:'}</b> {isEn ? 'Flex toes/fingers hourly.' : 'Saat başı parmak/ayak uçlarını oynat.'}</div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 2: FIRE & BURNING LPG GAS CYLINDER */}
      {tab === 'fire' && (
        <div className="space-y-4">
          {/* Flagship Highlight: Yanan Mutfak Tüpü (LPG) */}
          <div className="tactical-panel rounded-xl p-4 sm:p-5 border-2 border-[#f59e0b]/60 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-3">
              <div>
                <div className="font-mono text-[10px] font-bold uppercase tracking-wider text-[#ef4444]">
                  {isEn ? 'CRITICAL EMERGENCY SCENARIO' : 'HAYAT KURTARAN KRİTİK PROTOKOL'}
                </div>
                <h2 className="text-base font-bold text-[#f8fafc]">
                  {isEn ? 'How to Extinguish a Burning LPG / Gas Cylinder Safely' : 'Yanan Mutfak Tüpü (LPG / Doğalgaz) Nasıl Söndürülür?'}
                </h2>
              </div>
              <button
                onClick={() => onAskAi(isEn ? 'BLEVE hazard and safe extinguishing of a burning LPG gas cylinder and gas leak response' : 'Yanan mutfak tüpü ve doğalgaz kaçağında BLEVE riski ve müdahale')}
                className="rounded-md border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-3 py-1.5 text-xs font-bold text-[#ffc174]"
              >
                🤖 {isEn ? 'Ask AI Details' : 'AI ile Detay Sor'}
              </button>
            </div>

            <div className="rounded-lg border border-[#38bdf8]/40 bg-[#0c1e36]/60 p-3 text-xs text-[#bae6fd]">
              <b>{isEn ? 'Core Physics Fact:' : 'Temel Fizik Gerçeği:'}</b>{' '}
              {isEn
                ? 'Fire burning at the cylinder valve does NOT flash back inside the pressurized tank. Explosions (BLEVE) only happen when external fire OVERHEATS the steel cylinder body and boils the liquid LPG.'
                : 'Hortum/valf ucundan çıkan alev tüpün içine geri tepip tüpü patlatmaz! Tüpü patlatan tek şey, alevin veya ortam yangınının tüp metal gövdesini aşırı ısıtıp iç basıncı yırtılma sınırına çıkarmasıdır (BLEVE).'}
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-4">
              {[
                {
                  n: '1',
                  title: isEn ? 'Leak WITHOUT Fire Yet' : 'Gaz Kokusu Var Ama Alev Yoksa',
                  color: 'border-[#38bdf8]',
                  body: isEn
                    ? 'Touch ZERO light switches, doorbells, phone flash, or breakers (spark ignites room!). Open doors/windows wide, shut cylinder/main valve clockwise, evacuate and call 112 outside.'
                    : 'Elektrik düğmesine, zile, fişe, çakmağa ASLA dokunma! Pencere-kapıyı aç, tüp vanasını/ana vanayı saat yönüne kapat, binadan çıkıp dışarıdan 112 / 187’yi ara.',
                },
                {
                  n: '2',
                  title: isEn ? 'Keep Cylinder UPRIGHT' : 'Tüpü DAİMA DİK TUT!',
                  color: 'border-[#f59e0b]',
                  body: isEn
                    ? 'NEVER lay down or knock over a burning cylinder! Tipping lets liquid LPG spill out instead of vapor, instantly expanding the fireball 10x.'
                    : 'Yanan tüpü ASLA yan yatırma veya devirme! Yan yatan tüpten gaz yerine sıvı LPG fışkırır ve alevi anında 10 kat büyütür.',
                },
                {
                  n: '3',
                  title: isEn ? 'Wet Blanket + Close Valve' : 'Islak Battaniye & Vana Kapatma',
                  color: 'border-[#10b981]',
                  body: isEn
                    ? 'If cylinder stands upright and flame jets from valve/hose: soak & wring a thick cotton blanket/towel to shield hands/forearms. Approach from the SIDE (never lean over top), shut valve clockwise, or tightly wrap wet cloth over valve tip to cut oxygen.'
                    : 'Tamamen suyla ıslatılıp sıkılmış kalın pamuklu havlu/battaniye ile ellerini ve önünü siper et. Tüpe üstten değil YANDAN yaklaş; valf ulaşılırsa saat yönüne kapat, değilse ıslak bezi valf ağzına sıkıca sarıp havasını kes.',
                },
                {
                  n: '4',
                  title: isEn ? 'BLEVE Evacuation Sign!' : 'PATLAMA İŞARETİ — KAÇ!',
                  color: 'border-[#ef4444]',
                  body: isEn
                    ? 'If valve cannot close, spray water on tank body from behind cover. If hissing turns sharp/high-pitched, relief valve screams, or paint scorches: EVACUATE 150m IMMEDIATELY!'
                    : 'Vana kapanmıyor ve tüp ısınıyorsa uzaktan/siperden gövdeye su sık. Tıslama keskinleşip ıslığa dönerse veya boyası kabarıp kararırsa DERHAL 150 METRE UZAKLAŞ VE BETON SİPER AL!',
                },
              ].map((step) => (
                <div key={step.n} className={`rounded-lg border-t-4 ${step.color} bg-[#070b16] border border-[#1e293b] p-3.5 space-y-1.5`}>
                  <div className="flex items-center gap-2 font-bold text-xs text-[#f8fafc]">
                    <span className="rounded bg-[#1e293b] px-1.5 py-0.5 font-mono text-[#ffc174]">{isEn ? `STEP ${step.n}` : `ADIM ${step.n}`}</span>
                    <span>{step.title}</span>
                  </div>
                  <p className="text-xs leading-relaxed text-[#cbd5e1]">{step.body}</p>
                </div>
              ))}
            </div>
          </div>

          {/* Kitchen Grease Fire + Fire Classes Matrix */}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
            <div className="tactical-panel rounded-xl p-4 space-y-3 lg:col-span-5">
              <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
                <Flame className="h-4 w-4 text-[#ef4444]" />
                <span>{isEn ? 'Grease / Cooking Oil Pan Fire (Class F)' : 'Tava / Kızgın Yağ Yangını (F Sınıfı)'}</span>
              </div>
              <div className="rounded-lg border border-[#ef4444]/50 bg-[#7f1d1d]/30 p-3 text-xs font-bold text-[#fecaca]">
                ⛔ {isEn ? 'NEVER POUR WATER ON BURNING OIL! Water turns into steam 1700x volume and throws a ceiling-high fireball.' : 'Yanan yağa ASLA 1 damla bile su dökme! Su anında buharlaşıp tavayı patlatır ve mutfağı ateşe boğar.'}
              </div>
              <ol className="space-y-2 text-xs text-[#e2e8f0] pl-4 list-decimal">
                <li>{isEn ? 'Protect hands with oven mitts/fire blanket and SLIDE a flat metal pan lid horizontally over the pan.' : 'Metal bir tencere kapağını veya iyice sıkılmış nemli bezi eline siper ederek tavanın ÜSTÜNDEN değil YANDAN kaydırarak ağzını tamamen kapat.'}</li>
                <li>{isEn ? 'Turn off stove burner heat immediately.' : 'Ocağı kapat ve aspiratörü durdur (fan alevi bacaya çeker!).'}</li>
                <li>{isEn ? 'Leave lid CLOSED for at least 15–20 minutes until cool; lifting early re-ignites vapors.' : 'Kapağı en az 15–20 dakika tamamen soğuyana kadar ASLA kaldırma (erken açılırsa oksijen alıp tekrar parlar).'}</li>
              </ol>

              <div className="border-t border-[#1e293b] pt-2.5 text-xs space-y-1 text-[#cbd5e1]">
                <div className="font-bold text-[#ffc174]">{isEn ? 'Smoke Evacuation & Clothes on Fire' : 'Duman Tahliyesi & Kıyafet Tutuşması'}</div>
                <div>• <b>{isEn ? 'Crawl Low:' : 'Emekle:'}</b> {isEn ? 'Breathable air stays 30–50 cm from floor.' : 'Zehirli duman ve siyanür üstte toplanır; yerden 30–50 cm alçakta sürün.'}</div>
                <div>• <b>{isEn ? 'Back-of-Hand Door Check:' : 'Kapı Kontrolü:'}</b> {isEn ? 'Touch closed doors with back of hand before opening; if hot, stay out & seal bottom gap with wet towels.' : 'Kapalı kapıyı açmadan elin tersiyle yokla; sıcaksa açma, kapı altını ıslak bezle tıka!'}</div>
                <div>• <b>{isEn ? 'Stop-Drop-Roll:' : 'Dur-Yat-Yuvarlan:'}</b> {isEn ? 'Never run if clothes ignite; drop and roll smothering flames.' : 'Kıyafet tutuşursa ASLA koşma; yere yat, yüzünü kapatıp yuvarlan.'}</div>
              </div>
            </div>

            <div className="tactical-panel rounded-xl p-4 space-y-3 lg:col-span-7">
              <div className="text-sm font-bold text-[#f8fafc]">
                {isEn ? 'Fire Classes & Extinguisher Matrix' : 'Yangın Sınıfları & Doğru Söndürücü Matrisi'}
              </div>
              <div className="overflow-x-auto rounded-lg border border-[#1e293b]">
                <table className="w-full text-left text-xs border-collapse">
                  <thead>
                    <tr className="bg-[#151e33] text-[#ffc174] border-b border-[#334155]">
                      <th className="px-3 py-2">{isEn ? 'Class' : 'Sınıf'}</th>
                      <th className="px-3 py-2">{isEn ? 'Fuel Type' : 'Yanıcı Madde'}</th>
                      <th className="px-3 py-2">{isEn ? 'Correct Agent' : 'Doğru Söndürücü'}</th>
                      <th className="px-3 py-2 text-[#fca5a5]">{isEn ? 'FORBIDDEN' : 'YASAK'}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[#1e293b] bg-[#070b16]">
                    {FIRE_CLASSES.map((fc) => (
                      <tr key={fc.code} className="hover:bg-[#10182b]">
                        <td className="px-3 py-2 font-mono font-bold text-[#f59e0b]">{fc.code}</td>
                        <td className="px-3 py-2 font-medium text-[#f8fafc]">{isEn ? fc.nameEn : fc.nameTr}</td>
                        <td className="px-3 py-2 text-[#56e5a9]">{isEn ? fc.bestEn : fc.bestTr}</td>
                        <td className="px-3 py-2 text-[#fca5a5]">{isEn ? fc.forbidEn : fc.forbidTr}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 3: FLOOD & VEHICLE ESCAPE */}
      {tab === 'flood' && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            {[
              { depth: '15 cm', titleTr: 'Hızlı Akan Su İnsanı Devirir', titleEn: 'Knocks Down an Adult', descTr: 'Diz altı seviyesindeki akıntı bile dengenizi bozup sürükleyebilir; altında açık rögar gizli olabilir.', descEn: 'Fast moving knee-high water sweeps adults off their feet.', col: 'border-[#38bdf8] text-[#7bd0ff]' },
              { depth: '30 cm', titleTr: 'Binek Otomobili Yüzdürür', titleEn: 'Floats Passenger Cars', descTr: 'Aracın lastikleri yerle teması kaybedip kontrolü sıfırlanır.', descEn: 'Tires lose road grip and car begins drifting uncontrollably.', col: 'border-[#f59e0b] text-[#ffc174]' },
              { depth: '60 cm', titleTr: 'SUV & Kamyoneti Sürükler', titleEn: 'Sweeps Away SUVs & Trucks', descTr: 'Hiçbir 4x4 veya yüksek araca güvenip sele girmeyin — "Dön, Boğulma".', descEn: 'No 4x4 can hold traction against fast 60 cm flood currents.', col: 'border-[#ef4444] text-[#fca5a5]' },
            ].map((card) => (
              <div key={card.depth} className={`tactical-panel rounded-xl p-4 border-l-4 ${card.col} space-y-1`}>
                <div className="font-mono text-2xl font-bold">{card.depth}</div>
                <div className="text-xs font-bold text-[#f8fafc]">{isEn ? card.titleEn : card.titleTr}</div>
                <p className="text-xs text-[#94a3b8]">{isEn ? card.descEn : card.descTr}</p>
              </div>
            ))}
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
            {/* SWOCD Vehicle Rescue */}
            <div className="tactical-panel rounded-xl p-4 sm:p-5 space-y-3 lg:col-span-7 border-t-2 border-t-[#38bdf8]">
              <div className="flex items-center gap-2 text-sm font-bold text-[#f8fafc]">
                <LifeBuoy className="h-4 w-4 text-[#38bdf8]" />
                <span>{isEn ? 'Submerged Car Escape — Golden 60 Seconds (SWOCD)' : 'Suya Düşen / Sürüklenen Araçtan Kurtuluş (Altın 60 Saniye)'}</span>
              </div>
              <p className="text-xs text-[#94a3b8]">
                {isEn ? 'Do NOT waste time calling 112 inside a sinking car. You have 30–60 seconds while the car floats:' : 'Araba suya batarken telefonla yardım aramakla vakit kaybetme! Araç batmadan ilk 30–60 saniyede sırayla uygula:'}
              </p>
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {[
                  { n: '1', tTr: 'EMniyet Kemerini Çöz', tEn: 'SEATBELTS Off', dTr: 'Önce kendin, hemen ardından arka koltuktaki çocukların kemerini çöz.', dEn: 'Release your seatbelt first, then unbuckle children.' },
                  { n: '2', tTr: 'CAMI Hemen Aç veya Kır', tEn: 'OPEN / BREAK Side Window', dTr: 'Elektrikli cam motoru batana kadar ~30 sn çalışır. Açılmazsa ön cama DEĞİL, yan camın alt köşesine metal koltuk başlığı çubuğu / cam kırıcı ile vur!', dEn: 'Power windows work briefly; if stuck, smash bottom corner of SIDE window (NEVER windshield!).' },
                  { n: '3', tTr: 'Önce Çocukları Çıkar', tEn: 'OUT: Children First', dTr: 'Arka veya ön yan camdan çocukları dışarı it, ardından hızla dışarı yüz.', dEn: 'Push children out through open window first, then follow.' },
                  { n: '4', tTr: 'Kapı Neden Açılmaz?', tEn: 'Water Pressure Rule', dTr: 'Su yarıya kadar doluyken dış basınç kapıyı kilitler. Cam kırılmadıysa son ana kadar nefes tut, kabin tamamen dolup basınç eşitlenince kapı açılır.', dEn: 'Outer pressure pins doors shut until cabin completely fills.' },
                ].map((s) => (
                  <div key={s.n} className="rounded-lg border border-[#1e293b] bg-[#070b16] p-3 space-y-1">
                    <div className="font-mono text-xs font-bold text-[#7bd0ff]">{s.n}. {isEn ? s.tEn : s.tTr}</div>
                    <p className="text-xs text-[#cbd5e1]">{isEn ? s.dEn : s.dTr}</p>
                  </div>
                ))}
              </div>
            </div>

            {/* Flood Hygiene / Electrical / Actions */}
            <div className="tactical-panel rounded-xl p-4 space-y-3 lg:col-span-5">
              <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-2">
                <Droplets className="h-4 w-4 text-[#f59e0b]" />
                <span>{isEn ? 'Flash Flood Safety & Contamination Rules' : 'Sel Sırası & Sonrası Hayati Kurallar'}</span>
              </div>
              <ul className="space-y-2 text-xs text-[#cbd5e1]">
                <li className="rounded bg-[#070b16] border border-[#1e293b] p-2.5">
                  <b className="text-[#fca5a5]">{isEn ? 'Electrocution:' : 'Elektrik Çarpması:'}</b>{' '}
                  {isEn ? 'Never touch flooded panels or step into water near downed poles/transformers.' : 'Suya devrilmiş direk veya su basmış elektrik panosuna ASLA yaklaşma; elektrik suya iletilir.'}
                </li>
                <li className="rounded bg-[#070b16] border border-[#1e293b] p-2.5">
                  <b className="text-[#ffc174]">{isEn ? 'Sewage & Leptospirosis:' : 'Lağım & Salgın Riski:'}</b>{' '}
                  {isEn ? 'Floodwater carries sewage and chemicals; disinfect skin cuts immediately and discard non-canned food.' : 'Sel suyu kanalizasyon ve kimyasal içerir; küçük sıyrıkları bile derhal sabunlayıp temiz suyla yıka.'}
                </li>
                <li className="rounded bg-[#070b16] border border-[#1e293b] p-2.5">
                  <b className="text-[#56e5a9]">{isEn ? 'Water Chlorination:' : 'Su Arıtma:'}</b>{' '}
                  {isEn ? 'Treat cloudy tap/well water with double chlorine dose or 3-minute rolling boil.' : 'Bulanık şebeke suyunu en az 3 dk kaynat veya Tıbbi Triyajdaki bulanık su klor dozuyla arıt.'}
                </li>
              </ul>
              <button
                onClick={() => onNavigate('medical_vault')}
                className="w-full rounded-lg border border-[#10b981]/50 bg-[#10b981]/15 py-2 text-xs font-bold text-[#56e5a9] hover:bg-[#10b981] hover:text-[#0b1120]"
              >
                <HeartPulse className="inline h-3.5 w-3.5 mr-1" />
                {isEn ? 'Open Water Chlorination & Triage →' : 'Su Klorlama Hesaplayıcı & Triyaj →'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* TAB 4: INTERACTIVE 72h GO-BAG BUILDER */}
      {tab === 'gobag' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Config Sidebar */}
          <div className="tactical-panel rounded-xl p-4 space-y-4 lg:col-span-4">
            <div>
              <h2 className="text-sm font-bold text-[#f8fafc]">
                {isEn ? 'Smart 72-Hour Go-Bag Calculator' : 'Akıllı 72 Saat Acil Çanta Oluşturucu'}
              </h2>
              <p className="text-xs text-[#94a3b8]">
                {isEn ? 'Quantities adjust automatically to household profile:' : 'Hane sayınıza göre su, gıda ve ekipman miktarı otomatik hesaplanır:'}
              </p>
            </div>

            <div className="space-y-3 text-xs">
              <div>
                <div className="flex justify-between font-semibold mb-1">
                  <span>{isEn ? 'Household Size' : 'Kişi Sayısı'}</span>
                  <span className="font-mono text-[#f59e0b]">{people} {isEn ? 'People' : 'Kişi'}</span>
                </div>
                <input type="range" min={1} max={8} value={people} onChange={(e) => setPeople(Number(e.target.value))} className="w-full accent-[#f59e0b]" />
              </div>

              <div>
                <div className="flex justify-between font-semibold mb-1">
                  <span>{isEn ? 'Target Duration' : 'Planlanan Gün'}</span>
                  <span className="font-mono text-[#7bd0ff]">{days} {isEn ? 'Days' : 'Gün'} ({days * 24}h)</span>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  {[3, 7].map((d) => (
                    <button
                      key={d}
                      onClick={() => setDays(d)}
                      className={`rounded border py-1.5 font-mono font-bold ${
                        days === d ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#070b16] text-[#cbd5e1]'
                      }`}
                    >
                      {d} {isEn ? 'Days' : 'Gün'} ({d * 24}s)
                    </button>
                  ))}
                </div>
              </div>

              <div className="space-y-1.5 pt-1">
                <label className="flex items-center gap-2 rounded border border-[#1e293b] bg-[#070b16] p-2 cursor-pointer">
                  <input type="checkbox" checked={hasMed} onChange={(e) => setHasMed(e.target.checked)} className="accent-[#f59e0b]" />
                  <span>{isEn ? 'Chronic Medication Needed' : 'Kronik Hasta / Düzenli İlaç Var'}</span>
                </label>
                <label className="flex items-center gap-2 rounded border border-[#1e293b] bg-[#070b16] p-2 cursor-pointer">
                  <input type="checkbox" checked={hasBaby} onChange={(e) => setHasBaby(e.target.checked)} className="accent-[#f59e0b]" />
                  <span>{isEn ? 'Infant / Toddler in Household' : 'Bebek / Küçük Çocuk Var'}</span>
                </label>
                <label className="flex items-center gap-2 rounded border border-[#1e293b] bg-[#070b16] p-2 cursor-pointer">
                  <input type="checkbox" checked={hasPet} onChange={(e) => setHasPet(e.target.checked)} className="accent-[#f59e0b]" />
                  <span>{isEn ? 'Pet in Household' : 'Evcil Hayvan Var'}</span>
                </label>
              </div>
            </div>

            {/* Readiness Metrics */}
            <div className="rounded-lg border border-[#334155] bg-[#070b16] p-3.5 space-y-2.5">
              <div className="flex items-center justify-between font-mono text-xs">
                <span className="text-[#94a3b8]">{isEn ? 'Bag Readiness' : 'Hazırlık Durumu'}</span>
                <span className="font-bold text-[#56e5a9]">{bagPct}% ({bagDoneCount}/{allNeededIds.length})</span>
              </div>
              <div className="h-2 rounded-full bg-[#151e33] overflow-hidden">
                <div className="h-full bg-gradient-to-r from-[#f59e0b] to-[#10b981] transition-all" style={{ width: `${bagPct}%` }} />
              </div>
              <div className="grid grid-cols-2 gap-2 pt-1 font-mono text-[11px]">
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[#94a3b8] text-[10px]">{isEn ? 'Total Water' : 'Toplam Su'}</div>
                  <div className="font-bold text-[#7bd0ff]">{totalWaterLiters} L</div>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
                  <div className="text-[#94a3b8] text-[10px]">{isEn ? 'Est. Load (incl. water)' : 'Tahmini Ağırlık'}</div>
                  <div className="font-bold text-[#ffc174]">~{estWeightKg} kg</div>
                </div>
              </div>
              <div className="text-[10px] text-[#94a3b8]">
                💡 {isEn ? 'Tip: Store heavy water outside backpack or split across family members (max 15–20% body weight per pack).' : 'İpucu: Ağır su stoku birden fazla kişi çantasına veya çıkış kapısı yanına bölüştürülmelidir.'}
              </div>
            </div>

            <div className="flex gap-2">
              <button onClick={exportBagList} className="flex-1 rounded-lg bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]">
                <Download className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Export List' : 'Listeyi İndir (.txt)'}
              </button>
              <button onClick={() => window.print()} className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-2 text-xs text-[#cbd5e1]" title="Print">
                <Printer className="h-3.5 w-3.5" />
              </button>
              <button onClick={() => setBagChecked(new Set())} className="rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-2 text-xs text-[#94a3b8]" title="Reset">
                <RotateCcw className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          {/* Checklist */}
          <div className="tactical-panel rounded-xl p-4 space-y-3 lg:col-span-8">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-2.5">
              <div className="flex flex-wrap gap-1.5 text-xs">
                {[
                  ['all', isEn ? 'All' : 'Tümü'],
                  ['water', isEn ? 'Water' : 'Su'],
                  ['food', isEn ? 'Food' : 'Gıda'],
                  ['med', isEn ? 'Medical' : 'Tıp'],
                  ['tools', isEn ? 'Rescue Tools' : 'Kurtarma'],
                  ['power', isEn ? 'Power/Radio' : 'Güç/Radyo'],
                  ['docs', isEn ? 'Docs/USB' : 'Belge/USB'],
                  ['hygiene', isEn ? 'Hygiene' : 'Hijyen'],
                ].map(([id, lbl]) => (
                  <button
                    key={id}
                    onClick={() => setBagFilter(id)}
                    className={`rounded-md border px-2.5 py-1 text-[11px] font-semibold ${
                      bagFilter === id ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#070b16] text-[#94a3b8]'
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-2 max-h-[600px] overflow-y-auto pr-1">
              {activeBagItems.map((it) => {
                const isDone = bagChecked.has(it.id);
                return (
                  <label
                    key={it.id}
                    className={`flex items-start gap-3 rounded-lg border p-3 cursor-pointer transition ${
                      isDone ? 'border-[#10b981]/50 bg-[#10b981]/10' : 'border-[#1e293b] bg-[#070b16] hover:border-[#334155]'
                    }`}
                  >
                    <input
                      type="checkbox"
                      checked={isDone}
                      onChange={() => {
                        const n = new Set(bagChecked);
                        if (n.has(it.id)) n.delete(it.id); else n.add(it.id);
                        setBagChecked(n);
                      }}
                      className="mt-1 h-4 w-4 accent-[#10b981]"
                    />
                    <div className="flex-1 min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className={`text-xs font-bold ${isDone ? 'line-through text-[#94a3b8]' : 'text-[#f8fafc]'}`}>
                          {isDone && <Check className="inline h-3.5 w-3.5 text-[#56e5a9] mr-1" />}
                          {isEn ? it.nameEn : it.nameTr}
                        </span>
                        <div className="flex items-center gap-1.5 font-mono text-[11px]">
                          <span className={`rounded px-1.5 py-0.5 text-[10px] font-bold ${
                            it.priority === 'P1' ? 'bg-[#7f1d1d]/50 text-[#fca5a5]' : 'bg-[#1e293b] text-[#7bd0ff]'
                          }`}>
                            {it.priority}
                          </span>
                          <span className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[#ffc174] font-bold">
                            {it.qty} {isEn ? it.unitEn : it.unitTr}
                          </span>
                        </div>
                      </div>
                      <p className="text-[11px] text-[#94a3b8] leading-relaxed">{isEn ? it.whyEn : it.whyTr}</p>
                    </div>
                  </label>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* TAB 5: POST-DISASTER ROADMAP (0–72h & BEYOND) */}
      {tab === 'post' && (
        <div className="tactical-panel rounded-xl p-4 sm:p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#1e293b] pb-3">
            <div>
              <h2 className="text-sm font-bold text-[#f8fafc]">
                {isEn ? 'Post-Disaster Operational Decision Timeline (0–72+ Hours)' : 'Afet Sonrası Saatlik & Günlük İzlenecek Yol Haritası'}
              </h2>
              <p className="text-xs text-[#94a3b8]">
                {isEn ? 'Critical step-by-step survival, health, inspection, and shelter order after the initial impact:' : 'İlk sarsıntı, yangın veya sel geçtikten hemen sonra izlenecek resmi sıra:'}
              </p>
            </div>
            <div className="flex gap-1.5">
              {([
                ['quake', isEn ? 'After Earthquake' : 'Deprem Sonrası'],
                ['fire', isEn ? 'After Fire' : 'Yangın Sonrası'],
                ['flood', isEn ? 'After Flood' : 'Sel Sonrası'],
              ] as const).map(([k, lbl]) => (
                <button
                  key={k}
                  onClick={() => setPostKind(k)}
                  className={`rounded-md border px-3 py-1.5 text-xs font-bold ${
                    postKind === k ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#070b16] text-[#cbd5e1]'
                  }`}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {timelines[postKind].map((blk, bi) => (
              <div key={bi} className="rounded-lg border border-[#334155] bg-[#070b16] p-4 space-y-2.5">
                <div className="flex items-center gap-2 font-mono text-xs font-bold text-[#f59e0b]">
                  <Clock className="h-4 w-4 shrink-0" />
                  <span>{blk.window}</span>
                </div>
                <ul className="space-y-2">
                  {blk.items.map((item, ii) => (
                    <li key={ii} className="flex items-start gap-2 text-xs text-[#e2e8f0] leading-relaxed">
                      <CheckCircle2 className="h-3.5 w-3.5 text-[#10b981] shrink-0 mt-0.5" />
                      <span>{item}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </div>

          <div className="flex flex-wrap gap-2 pt-2 border-t border-[#1e293b]">
            <button onClick={() => onNavigate('map')} className="rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-2 text-xs font-bold text-[#7bd0ff]">
              🗺️ {isEn ? 'View Assembly Areas & Hospitals on Map →' : 'Haritada Toplanma Alanı / Hastane / Su Gör →'}
            </button>
            <button onClick={() => onNavigate('medical_vault')} className="rounded-lg border border-[#10b981]/40 bg-[#10b981]/15 px-3 py-2 text-xs font-bold text-[#56e5a9]">
              🩺 {isEn ? 'Water Chlorination, Burn & Triage Tools →' : 'Su Klorlama, Yanık & Triyaj Araçları →'}
            </button>
            <button onClick={() => onNavigate('pdf')} className="rounded-lg border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-3 py-2 text-xs font-bold text-[#ffc174]">
              📚 {isEn ? 'Read AFAD / Army Field Manuals →' : 'AFAD & Hayatta Kalma PDF Kitaplarını Aç →'}
            </button>
          </div>
        </div>
      )}

      {/* TAB 6: ADVANCED FIELD, FOREST, SOLAR & SIGNAL TACTICS */}
      {tab === 'tactics' && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            {FIELD_TACTICS.map((tc) => (
              <div key={tc.id} className="tactical-panel rounded-xl p-4 sm:p-5 space-y-3 flex flex-col justify-between">
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2 py-0.5 font-mono text-[10px] font-bold text-[#56e5a9]">
                      {isEn ? tc.badgeEn : tc.badgeTr}
                    </span>
                    <button
                      onClick={() => onAskAi(isEn ? tc.aiPromptEn : tc.aiPromptTr)}
                      className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2.5 py-1 text-[11px] font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120]"
                    >
                      {isEn ? 'Ask AI for Deeper Scenario →' : 'AI’dan Detaylı Senaryo İste →'}
                    </button>
                  </div>
                  <h3 className="text-sm font-bold text-[#f8fafc]">{isEn ? tc.titleEn : tc.titleTr}</h3>
                  <p className="text-xs text-[#94a3b8] leading-relaxed">{isEn ? tc.summaryEn : tc.summaryTr}</p>
                  <ol className="space-y-1.5 pt-1 text-xs text-[#e2e8f0]">
                    {(isEn ? tc.stepsEn : tc.stepsTr).map((st, idx) => (
                      <li key={idx} className="rounded border border-[#1e293b] bg-[#070b16] px-3 py-2 leading-relaxed">
                        <span className="font-mono font-bold text-[#38bdf8] mr-1.5">{idx + 1}.</span>
                        {st}
                      </li>
                    ))}
                  </ol>
                </div>
              </div>
            ))}
          </div>
          <div className="flex flex-wrap gap-2">
            <button onClick={() => onNavigate('ops_journal')} className="rounded-lg border border-[#10b981]/50 bg-[#10b981]/15 px-3.5 py-2 text-xs font-bold text-[#56e5a9]">
              📋 {isEn ? 'Log Field Observations & Tasks in Journal →' : 'Saha Gözlem & Görevlerini Günlüğe Kaydet →'}
            </button>
            <button onClick={() => onNavigate('map')} className="rounded-lg border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-3.5 py-2 text-xs font-bold text-[#7bd0ff]">
              🧭 {isEn ? 'Open MGRS & Radar Map →' : 'MGRS & Mesafe Radarlı Haritayı Aç →'}
            </button>
          </div>
        </div>
      )}

      {/* TAB 7: SHELTER LOGISTICS & RATION BUDGET */}
      {tab === 'logistics' && <ShelterLogisticsPanel isEn={isEn} />}

      {/* TAB 8: SDR, APRS, SATDUMP WEATHER OVERLAY & WINLINK ICS-213 */}
      {tab === 'sdr' && <SdrAprsIcsPanel isEn={isEn} onOpenMapPin={onOpenMapPin} />}

      {/* TAB 9: RADIO ELECTRONICS LAB, FM TX/RX CIRCUITS & RF CALCULATORS */}
      {tab === 'rf_lab' && <RadioElectronicsLab isEn={isEn} onNavigate={onNavigate} onAskAi={onAskAi} />}
    </div>
  );
}

