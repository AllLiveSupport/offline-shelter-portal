import { useEffect, useRef, useState } from 'react';
import { ArrowLeftRight, BookMarked, Copy, Download, FileUp, Globe, Languages, Square, Volume2 } from 'lucide-react';
import { speakOfflineTts, stopAllOfflineTts } from '../components/OfflineTtsButton';
import { useLang } from '../i18n';
import type { SystemSnapshot } from '../types';
import { translateTextChunked, uint8ToBase64 } from '../utils/chunkTranslate';

interface LangInfo {
  code: string;
  name: string;
  targets: string[];
}

interface PackInfo {
  code: string;
  name: string;
  installed: boolean;
}

const TEMPLATES: [string, string, string, string, string][] = [
  ['Turnike (EN→TR)', 'Tourniquet (EN→TR)', 'en', 'tr', 'Apply a tourniquet 5-7 cm above the bleeding wound, never over a joint. Note the exact time on the strap.'],
  ['Su Klorlama (EN→TR)', 'Chlorination (EN→TR)', 'en', 'tr', 'Add 2 drops of 5% unscented household bleach per liter of clear water (4 drops if cloudy) and wait 30 minutes.'],
  ['Hipotermi (EN→TR)', 'Hypothermia (EN→TR)', 'en', 'tr', 'Move the patient to dry shelter, remove wet clothing, cover head and core with warm dry blankets.'],
  ['Acil Yardım (TR→EN)', 'Emergency Aid (TR→EN)', 'tr', 'en', 'Burada yaralılar var, temiz su ve tıbbi ekipman gerekiyor. Koordinatlarımızı MGRS olarak paylaşıyoruz.'],
];

const PHRASEBOOK: {
  cat: string;
  catEn: string;
  items: { tr: string; en: string; ar: string; de: string; ru: string; fr: string; fa: string; uk: string; es: string }[];
}[] = [
  {
    cat: 'Tıbbi & Yaralı',
    catEn: 'Medical & Trauma',
    items: [
      {
        tr: 'Acil doktor / ilk yardım gerekiyor, ağır kanama var.',
        en: 'Emergency doctor / first aid needed, severe bleeding.',
        ar: 'نحتاج إلى طبيب طوارئ / إسعافات أولية، يوجد نزيف حاد.',
        de: 'Notarzt / Erste Hilfe benötigt, starke Blutung.',
        ru: 'Срочно нужен врач / первая помощь, сильное кровотечение.',
        fr: 'Médecin d’urgence / premiers secours nécessaires, hémorragie sévère.',
        fa: 'پزشک اورژانس / کمک‌های اولیه نیاز است، خونریزی شدید وجود دارد.',
        uk: 'Терміново потрібен лікар / перша допомога, сильна кровотеча.',
        es: 'Se necesita médico de urgencias / primeros auxilios, hemorragia grave.',
      },
      {
        tr: 'Nefes alamıyor / bilinci kapalı, yerinden oynatmayın.',
        en: 'Cannot breathe / unconscious, do not move the patient.',
        ar: 'لا يستطيع التنفس / فاقد الوعي، لا تحرك المصاب.',
        de: 'Atmet nicht / bewusstlos, Patienten nicht bewegen.',
        ru: 'Не дышит / без сознания, не перемещайте пострадавшего.',
        fr: 'Ne respire pas / inconscient, ne pas déplacer le blessé.',
        fa: 'نفس نمی‌کشد / بیهوش است، بیمار را حرکت ندهید.',
        uk: 'Не дихає / без свідомості, не переміщуйте постраждалого.',
        es: 'No respira / inconsciente, no mueva al paciente.',
      },
      {
        tr: 'Hangi ilaçlara alerjiniz veya kronik hastalığınız var?',
        en: 'Do you have any drug allergies or chronic illnesses?',
        ar: 'هل لديك حساسية من أدوية أو أمراض مزمنة؟',
        de: 'Haben Sie Medikamentenallergien oder chronische Krankheiten?',
        ru: 'Есть ли у вас аллергия на лекарства или хронические заболевания?',
        fr: 'Avez-vous des allergies médicamenteuses ou maladies chroniques ?',
        fa: 'آیا به دارویی حساسیت یا بیماری مزمن دارید؟',
        uk: 'Чи є у вас алергія на ліки або хронічні захворювання?',
        es: '¿Tiene alergias a medicamentos o enfermedades crónicas?',
      },
    ],
  },
  {
    cat: 'Kurtarma & Barınak',
    catEn: 'Rescue & Shelter',
    items: [
      {
        tr: 'Enkaz altında ses var, buraya sessizlik ve kurtarma ekibi lazım.',
        en: 'Voices heard under rubble, keep quiet and send rescue team here.',
        ar: 'هناك أصوات تحت الأنقاض، التزموا الصمت وأرسلوا فريق إنقاذ هنا.',
        de: 'Stimmen unter den Trümmern, Ruhe bewahren und Rettungsteam schicken.',
        ru: 'Под завалами слышны голоса, соблюдайте тишину, нужна команда спасателей.',
        fr: 'Voix sous les décombres, silence et équipe de secours requise ici.',
        fa: 'زیر آوار صدا هست، سکوت کنید و تیم نجات بفرستید.',
        uk: 'Під завалами чутно голоси, дотримуйтесь тиші, потрібні рятувальники.',
        es: 'Se oyen voces bajo los escombros, guarden silencio y envíen rescate.',
      },
      {
        tr: 'Güvenli toplanma alanı ve barınak ne tarafta?',
        en: 'Which way is the safe assembly area and shelter?',
        ar: 'في أي اتجاه تقع منطقة التجمع الآمنة والمأوى؟',
        de: 'Wo geht es zum sicheren Sammelplatz und Schutzraum?',
        ru: 'В какой стороне безопасное место сбора и укрытие?',
        fr: 'Dans quelle direction se trouve le point de rassemblement sûr et l’abri ?',
        fa: 'محل تجمع امن و پناهگاه از کدام طرف است؟',
        uk: 'У якому напрямку безпечне місце збору та укриття?',
        es: '¿Hacia dónde está el punto de encuentro seguro y el refugio?',
      },
    ],
  },
  {
    cat: 'Su, Gıda & İletişim',
    catEn: 'Water, Food & Comms',
    items: [
      {
        tr: 'Bu su içilebilir mi, yoksa kaynatmalı / klorlamalı mıyız?',
        en: 'Is this water safe to drink, or must we boil / chlorinate it?',
        ar: 'هل هذا الماء صالح للشرب أم يجب غليه / تعقيمه بالكلور؟',
        de: 'Ist dieses Wasser trinkbar oder muss man es abkochen / chloren?',
        ru: 'Эту воду можно пить или нужно кипятить / хлорировать?',
        fr: 'Cette eau est-elle potable ou faut-il la faire bouillir / chlorer ?',
        fa: 'آیا این آب آشامیدنی است یا باید آن را بجوشانیم / کلر بزنیم؟',
        uk: 'Чи можна пити цю воду, чи її треба кип’ятити / хлорувати?',
        es: '¿Esta agua es potable o hay que hervirla / clorarla?',
      },
      {
        tr: 'Telefon çekmiyor, telsiz frekansını ve MGRS koordinatını yazın.',
        en: 'No mobile signal, write down the radio frequency and MGRS coordinate.',
        ar: 'لا توجد شبكة هاتف، اكتب تردد اللاسلكي وإحداثيات MGRS.',
        de: 'Kein Mobilfunknetz, notieren Sie Funkfrequenz und MGRS-Koordinate.',
        ru: 'Нет связи, запишите радиочастоту и координаты MGRS.',
        fr: 'Pas de réseau mobile, notez la fréquence radio et les coordonnées MGRS.',
        fa: 'آنتن موبایل نیست، فرکانس بی‌سیم و مختصات MGRS را بنویسید.',
        uk: 'Немає мобільного зв’язку, запишіть радіочастоту та координати MGRS.',
        es: 'Sin señal móvil, anote la frecuencia de radio y coordenada MGRS.',
      },
    ],
  },
];

export function TranslationStudio({ usbRoot = '', snap }: { usbRoot?: string; snap?: SystemSnapshot }) {
  const { lang: uiLang } = useLang();
  const isEn = uiLang === 'en';
  const [langs, setLangs] = useState<LangInfo[]>([
    { code: 'en', name: isEn ? 'English (EN)' : 'İngilizce (EN)', targets: ['tr'] },
    { code: 'tr', name: isEn ? 'Turkish (TR)' : 'Türkçe (TR)', targets: ['en'] },
  ]);
  const [packs, setPacks] = useState<PackInfo[]>([]);
  const [srcLang, setSrcLang] = useState('auto');
  const [tgtLang, setTgtLang] = useState(isEn ? 'en' : 'tr');
  const [src, setSrc] = useState('');
  const [dst, setDst] = useState('');
  const [live, setLive] = useState(true);
  const [stat, setStat] = useState(isEn ? 'Ready (Argos CTranslate2 int8 • Offline)' : 'Hazır (Argos CTranslate2 int8 • Çevrimdışı)');
  const [sub, setSub] = useState<'studio' | 'phrasebook' | 'packs'>('studio');
  const [pbLang, setPbLang] = useState<'en' | 'ar' | 'de' | 'ru' | 'uk' | 'fr' | 'fa' | 'es'>('ar');
  const [packBusy, setPackBusy] = useState('');
  const [argosOnline, setArgosOnline] = useState<boolean | null>(null);
  const [copiedId, setCopiedId] = useState('');
  const [truncWarn, setTruncWarn] = useState('');
  const transAbortRef = useRef<AbortController | null>(null);

  const copyFallback = (text: string, id = 'dst') => {
    try { navigator.clipboard?.writeText(text); } catch {}
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      document.body.removeChild(ta);
    } catch {}
    setCopiedId(id);
    setTimeout(() => setCopiedId(''), 1400);
  };

  const refreshLangs = async () => {
    try {
      const r = await fetch('/api/translate/languages');
      if (r.ok) {
        setLangs(await r.json());
        setArgosOnline(true);
        setStat(isEn ? 'Ready (Argos CTranslate2 int8 • Offline)' : 'Hazır (Argos CTranslate2 int8 • Çevrimdışı)');
      } else {
        setArgosOnline(false);
        setStat(isEn ? 'Argos translation server not started yet.' : 'Argos çeviri servisi henüz başlatılmadı.');
      }
      const rp = await fetch('/api/translate/available-packs');
      if (rp.ok) {
        const j = await rp.json();
        setPacks(j.packs || []);
      }
    } catch {
      setArgosOnline(false);
      setStat(isEn ? 'Argos server offline — click Start Engine or install missing runtime.' : 'Argos çeviri servisi kapalı — Başlat butonuna basın.');
    }
  };

  const startArgosService = async () => {
    setStat(isEn ? 'Starting Argos CTranslate2 translation server...' : 'Argos CTranslate2 çeviri sunucusu başlatılıyor...');
    try {
      await fetch('/api/services/start-all', { method: 'POST' });
      setTimeout(refreshLangs, 1400);
    } catch {}
  };

  useEffect(() => {
    refreshLangs();
  }, [usbRoot]);

  useEffect(() => {
    const onRef = () => {
      refreshLangs();
      setTimeout(refreshLangs, 1400);
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, []);

  const runTranslate = async (textVal = src, sL = srcLang, tL = tgtLang) => {
    if (!textVal.trim()) { setDst(''); return; }
    try { transAbortRef.current?.abort(); } catch {}
    const ac = new AbortController();
    transAbortRef.current = ac;
    setStat(isEn ? 'Translating...' : 'Çevriliyor...');
    const t0 = performance.now();
    try {
      const res = await translateTextChunked({
        text: textVal,
        source: sL,
        target: tL,
        maxChunkChars: 2400,
        signal: ac.signal,
        onProgress: (p) => {
          if (ac.signal.aborted) return;
          setDst(p.translatedSoFar);
          if (p.totalChunks > 1) {
            const pct = Math.round((p.doneChunks / p.totalChunks) * 100);
            setStat(
              isEn
                ? `Translating long text (${p.doneChunks}/${p.totalChunks} chunks • ${pct}%)...`
                : `Uzun metin çevriliyor (${p.doneChunks}/${p.totalChunks} parça • %${pct})...`
            );
          }
        },
      });
      if (ac.signal.aborted) return;
      setDst(res.translatedText || '');
      const chunkNote = res.chunks > 1 ? ` • ${res.chunks} ${isEn ? 'chunks' : 'parça'}` : '';
      setStat(
        isEn
          ? `Done (${res.sourceLang.toUpperCase()}→${res.targetLang.toUpperCase()}${chunkNote} • ${Math.round(performance.now() - t0)} ms)`
          : `Tamamlandı (${res.sourceLang.toUpperCase()}→${res.targetLang.toUpperCase()}${chunkNote} • ${Math.round(performance.now() - t0)} ms)`
      );
    } catch (e: any) {
      if (e?.name !== 'AbortError') {
        const msg = String(e?.message || e || '');
        if (msg.includes('HTTP') || msg.includes('paket') || msg.includes('Model')) {
          setStat(`${isEn ? 'Error' : 'Hata'}: ${msg}`);
        } else {
          setStat(`${isEn ? 'Waiting for engine:' : 'Servis bekleniyor:'} ${msg}`);
        }
      }
    }
  };

  useEffect(() => {
    if (!live || !src.trim() || sub !== 'studio') return;
    const delay = src.length > 8000 ? 900 : 420;
    const t = setTimeout(() => runTranslate(src, srcLang, tgtLang), delay);
    return () => clearTimeout(t);
  }, [src, srcLang, tgtLang, live, sub]);

  const handleFile = async (f?: File) => {
    if (!f) return;
    setTruncWarn('');
    setStat(isEn ? `Reading ${f.name}...` : `${f.name} okunuyor...`);
    try {
      const low = f.name.toLowerCase();
      if (low.endsWith('.txt') || low.endsWith('.md') || low.endsWith('.csv') || low.endsWith('.srt') || low.endsWith('.vtt')) {
        const rawText = (await f.text()).trim();
        if (!rawText) {
          setStat(isEn ? 'Error: File has no readable text.' : 'Hata: Dosyada okunabilir metin yok.');
          return;
        }
        setSrc(rawText);
        await runTranslate(rawText, srcLang, tgtLang);
        return;
      }

      const buf = new Uint8Array(await f.arrayBuffer());
      const contentB64 = uint8ToBase64(buf);
      const r = await fetch('/api/translate/translate-file', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          filename: f.name,
          content_b64: contentB64,
          source: srcLang,
          target: tgtLang,
          extract_only: true,
          max_pages: 300,
          max_chars: 500000,
        }),
      });
      const j = await r.json();
      if (!r.ok || j.error) {
        setStat(`${isEn ? 'Error' : 'Hata'}: ${j.error || (isEn ? 'Translation service is not ready.' : 'Çeviri servisi hazır değil.')}`);
        return;
      }
      const extracted = String(j.sourceText || '');
      setSrc(extracted);
      if (j.truncated) {
        setTruncWarn(
          isEn
            ? `Notice: Very large document trimmed to ceiling (${j.processedPages || '?'}/${j.totalPages || '?'} pages).`
            : `Bilgi: Çok büyük kitap tavan sınıra kadar alındı (${j.processedPages || '?'}/${j.totalPages || '?'} sayfa).`
        );
      }
      if (j.translatedText && !j.extractOnly) {
        setDst(j.translatedText || '');
        setStat(isEn ? `Document translated: ${f.name}` : `Belge çevrildi: ${f.name}`);
      } else if (extracted.trim()) {
        await runTranslate(extracted, srcLang, tgtLang);
      } else {
        setStat(isEn ? 'No readable text layer found in document (run OCR first).' : 'Belgede okunabilir metin katmanı bulunamadı (önce OCR çalıştırın).');
      }
    } catch (e: any) {
      setStat(`${isEn ? 'Document error:' : 'Belge hatası:'} ${String(e?.message || e)}`);
    }
  };

  const installPack = async (code: string) => {
    setPackBusy(code);
    setStat(isEn ? `Downloading ${code.toUpperCase()}↔EN Argos neural pack...` : `${code.toUpperCase()}↔EN Argos nöral paketi indiriliyor...`);
    try {
      const r = await fetch('/api/translate/install-pack', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ code }),
      });
      const j = await r.json();
      if (j.ok) {
        setStat(isEn ? `Installed: ${(j.installed || []).join(', ')} — now 100% offline!` : `Kuruldu: ${(j.installed || []).join(', ')} — artık 100% çevrimdışı!`);
        refreshLangs();
      } else {
        setStat(j.error || (isEn ? 'Failed to install package.' : 'Paket kurulamadı.'));
      }
    } catch (e: any) {
      setStat(String(e?.message || e));
    }
    setPackBusy('');
  };

  const [speakingKey, setSpeakingKey] = useState<string | null>(null);

  const speak = (text: string, lang: string, key = 'main') => {
    if (!text.trim()) return;
    if (speakingKey === key) {
      stopAllOfflineTts();
      setSpeakingKey(null);
      return;
    }
    void speakOfflineTts(text, lang, {
      onStart: () => setSpeakingKey(key),
      onEnd: () => setSpeakingKey((cur) => (cur === key ? null : cur)),
      onError: () => setSpeakingKey((cur) => (cur === key ? null : cur)),
    });
  };

  const downloadDst = () => {
    if (!dst) return;
    const url = URL.createObjectURL(new Blob([dst], { type: 'text/plain;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = isEn ? `translation_${tgtLang}.txt` : `ceviri_${tgtLang}.txt`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  return (
    <div className="space-y-4">
      {/* Header + Mode Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] p-4">
        <div className="flex items-center gap-2">
          <Languages className="h-5 w-5 text-[#38bdf8]" />
          <div>
            <h2 className="font-bold text-sm text-[#f8fafc]">
              {isEn ? 'Offline Neural Translation Studio (Argos + 7-Language Phrasebook)' : 'Çok Dilli Çevrimdışı Çeviri Stüdyosu (Argos + 7 Dil İfade Bankası)'}
            </h2>
            <p className="text-[11px] text-[#94a3b8]">{stat}</p>
          </div>
        </div>
        <div className="flex flex-wrap gap-1.5 text-xs font-semibold">
          {snap?.models.some((m) => /translategemma/i.test(m.filename)) && (
            <button
              type="button"
              onClick={async () => {
                const tg = snap.models.find((m) => /translategemma/i.test(m.filename));
                if (!tg) return;
                setStat(isEn ? `Switching KoboldCpp to ${tg.filename}...` : `KoboldCpp -> ${tg.filename} geçiliyor...`);
                try {
                  const r = await fetch('/api/ai/switch', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ ...snap.ai_config, model: tg.filename, gpu_layers: tg.recommended_layers, context_size: tg.recommended_ctx }),
                  });
                  const j = await r.json();
                  setStat(j.ok
                    ? (isEn ? `✓ TranslateGemma 55-Lang Ready (${tg.filename})` : `✓ TranslateGemma 55-Dil AI Hazır (${tg.filename})`)
                    : (j.error || 'Hot-swap error'));
                } catch {}
              }}
              className={`rounded border px-2.5 py-1.5 font-mono text-[11px] ${
                snap.services.active_ai_model && /translategemma/i.test(snap.services.active_ai_model)
                  ? 'border-[#10b981] bg-[#10b981]/20 text-[#6ee7b7]'
                  : 'border-[#38bdf8]/40 bg-[#0b1120] text-[#7bd0ff] hover:border-[#f59e0b]'
              }`}
            >
              🌐 {isEn ? 'TranslateGemma 55-Lang AI' : 'TranslateGemma 55-Dil AI'}
            </button>
          )}
          {argosOnline === false && (
            <button onClick={startArgosService} className="rounded border border-[#10b981] bg-[#10b981] px-3 py-1.5 font-bold text-[#0b1120]">
              {isEn ? 'Start Argos Engine' : 'Argos Motorunu Başlat'}
            </button>
          )}
          <button onClick={() => setSub('studio')} className={`rounded border px-3 py-1.5 ${sub === 'studio' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]'}`}>
            {isEn ? `Neural Translate (${langs.length} Langs)` : `Nöral Çeviri (${langs.length} Dil)`}
          </button>
          <button onClick={() => setSub('phrasebook')} className={`rounded border px-3 py-1.5 ${sub === 'phrasebook' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]'}`}>
            <BookMarked className="inline h-3.5 w-3.5 mr-1" />{isEn ? '7-Lang Emergency Phrasebook' : '7 Dilli Acil İfade Bankası'}
          </button>
          <button onClick={() => setSub('packs')} className={`rounded border px-3 py-1.5 ${sub === 'packs' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120]'}`}>
            <Globe className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Extra Language Packs' : 'Ek Dil Paketleri'}
          </button>
        </div>
      </div>

      {sub === 'studio' && (
        <>
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <select value={srcLang} onChange={(e) => setSrcLang(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
                <option value="auto">{isEn ? 'Auto Detect' : 'Otomatik Algıla (Auto)'}</option>
                {langs.map((l) => <option key={l.code} value={l.code}>{l.name}</option>)}
              </select>
              <button
                onClick={() => {
                  const nextSrc = tgtLang;
                  const nextTgt = srcLang === 'auto' ? (tgtLang === 'tr' ? 'en' : 'tr') : srcLang;
                  setSrcLang(nextSrc);
                  setTgtLang(nextTgt);
                  if (dst) { setSrc(dst); setDst(''); }
                }}
                className="rounded border border-[#334155] bg-[#0b1120] p-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
                title={isEn ? 'Swap languages' : 'Dilleri değiştir'}
              >
                <ArrowLeftRight className="h-3.5 w-3.5" />
              </button>
              <select value={tgtLang} onChange={(e) => setTgtLang(e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#7bd0ff]">
                {langs.map((l) => <option key={l.code} value={l.code}>{l.name}</option>)}
              </select>
              <label className="flex items-center gap-1.5 ml-2 text-[#cbd5e1] cursor-pointer">
                <input type="checkbox" checked={live} onChange={(e) => setLive(e.target.checked)} className="accent-[#10b981]" />
                {isEn ? 'Translate as you type' : 'Yazarken anlık çevir'}
              </label>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <label className="cursor-pointer rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 font-semibold text-[#7bd0ff]">
                <FileUp className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Translate Doc (.txt / .md / .pdf)' : 'Belge Çevir (.txt / .md / .pdf)'}
                <input type="file" accept=".txt,.md,.pdf" className="hidden" onChange={(e) => { handleFile(e.target.files?.[0]); e.target.value = ''; }} />
              </label>
              <button onClick={() => runTranslate()} className="rounded bg-[#f59e0b] px-4 py-1.5 font-bold text-[#0b1120]">
                {isEn ? 'Translate' : 'Çevir'}
              </button>
            </div>
          </div>

          {truncWarn && (
            <div className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-3 py-1.5 text-xs text-[#fcd34d]">
              {truncWarn}
            </div>
          )}

          <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="text-[#94a3b8]">{isEn ? 'Quick Templates:' : 'Acil Şablonlar:'}</span>
            {TEMPLATES.map(([nameTr, nameEn, sL, tL, txt]) => (
              <button key={nameTr} onClick={() => { setSrcLang(sL); setTgtLang(tL); setSrc(txt); runTranslate(txt, sL, tL); }} className="rounded border border-[#334155] bg-[#111827] px-2.5 py-1 text-[#cbd5e1] hover:border-[#f59e0b]">
                {isEn ? nameEn : nameTr}
              </button>
            ))}
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <div className="space-y-1">
              <textarea
                value={src}
                onChange={(e) => setSrc(e.target.value)}
                placeholder={isEn ? 'Type or paste source text here, or upload a .pdf/.txt document above...' : 'Kaynak metni buraya yazın veya yukarıdan PDF/TXT belge yükleyin...'}
                className="h-[420px] w-full rounded-lg border border-[#334155] bg-[#0b1120] p-4 text-sm leading-relaxed text-[#f8fafc]"
              />
            </div>
            <div className="space-y-2">
              <textarea
                value={dst}
                readOnly
                placeholder={isEn ? 'Translation result...' : 'Çeviri sonucu...'}
                className="h-[380px] w-full rounded-lg border border-[#334155] bg-[#0b1120] p-4 text-sm leading-relaxed text-[#7bd0ff]"
              />
              <div className="flex gap-2 text-xs">
                <button onClick={() => speak(dst, tgtLang, 'dst')} className={`rounded border px-3 py-1.5 ${speakingKey === 'dst' ? 'border-[#ef4444]/60 bg-[#93000a] text-[#ffdad6]' : 'border-[#334155] bg-[#111827] text-[#cbd5e1] hover:border-[#38bdf8]'}`}>
                  {speakingKey === 'dst' ? <Square className="inline h-3.5 w-3.5 mr-1 fill-current" /> : <Volume2 className="inline h-3.5 w-3.5 mr-1" />}
                  {speakingKey === 'dst' ? (isEn ? 'Stop' : 'Durdur') : (isEn ? 'Speak' : 'Sesli Oku')}
                </button>
                <button onClick={() => dst && copyFallback(dst, 'dst')} className="rounded border border-[#334155] bg-[#111827] px-3 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]">
                  <Copy className="inline h-3.5 w-3.5 mr-1" />{copiedId === 'dst' ? (isEn ? 'Copied ✓' : 'Kopyalandı ✓') : (isEn ? 'Copy' : 'Kopyala')}
                </button>
                <button onClick={downloadDst} className="rounded border border-[#334155] bg-[#111827] px-3 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]">
                  <Download className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Save .txt' : '.txt İndir'}
                </button>
              </div>
            </div>
          </div>
        </>
      )}

      {sub === 'phrasebook' && (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3 text-xs">
            <span className="text-[#cbd5e1]">{isEn ? '100% Offline Emergency Phrasebook — Select Target Language:' : '%100 Çevrimdışı Acil İfade Bankası — Hedef Dil Seçin:'}</span>
            <div className="flex flex-wrap gap-1.5">
              {([
                ['ar', 'العربية (AR)'],
                ['fa', 'فارسی (FA)'],
                ['ru', 'Русский (RU)'],
                ['uk', 'Українська (UK)'],
                ['de', 'Deutsch (DE)'],
                ['fr', 'Français (FR)'],
                ['es', 'Español (ES)'],
                ['en', 'English (EN)'],
              ] as const).map(([code, lbl]) => (
                <button key={code} onClick={() => setPbLang(code)} className={`rounded border px-2.5 py-1 font-semibold ${pbLang === code ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}>
                  {lbl}
                </button>
              ))}
            </div>
          </div>
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
            {PHRASEBOOK.map((grp) => (
              <div key={grp.cat} className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
                <h3 className="font-bold text-sm text-[#f59e0b]">{isEn ? grp.catEn : grp.cat}</h3>
                {grp.items.map((it, idx) => (
                  <div key={idx} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-1.5">
                    <div className="font-semibold text-[#f8fafc]">{isEn ? it.en : it.tr}</div>
                    <div className="text-[#7bd0ff] text-sm leading-relaxed" dir={pbLang === 'ar' || pbLang === 'fa' ? 'rtl' : 'ltr'}>
                      {it[pbLang]}
                    </div>
                    <div className="flex gap-2 pt-1">
                      <button onClick={() => speak(it[pbLang], pbLang, `pb_${grp.cat}_${idx}`)} className={`rounded border px-2 py-0.5 text-[10px] ${speakingKey === `pb_${grp.cat}_${idx}` ? 'border-[#ef4444]/60 bg-[#93000a] text-[#ffdad6]' : 'border-[#334155] text-[#cbd5e1]'}`}>
                        {speakingKey === `pb_${grp.cat}_${idx}` ? <Square className="inline h-3 w-3 mr-1 fill-current" /> : <Volume2 className="inline h-3 w-3 mr-1" />}
                        {speakingKey === `pb_${grp.cat}_${idx}` ? (isEn ? 'Stop' : 'Durdur') : (isEn ? 'Speak' : 'Oku')}
                      </button>
                      <button onClick={() => copyFallback(it[pbLang], `pb_${idx}`)} className="rounded border border-[#334155] px-2 py-0.5 text-[10px] text-[#cbd5e1]">
                        {copiedId === `pb_${idx}` ? (isEn ? 'Copied ✓' : 'Kopyalandı ✓') : (isEn ? 'Copy' : 'Kopyala')}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            ))}
          </div>
        </div>
      )}

      {sub === 'packs' && (
        <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
          <div className="text-xs text-[#cbd5e1]">
            {isEn
              ? <>Your disk bundles <b className="text-[#56e5a9]">TR ↔ EN</b> Argos models offline. While online, click below (or use <b>Setup & Downloader → Catalog</b> for multi-disk selection) to install extra bidirectional CTranslate2 language packs (AR, FA, RU, UK, DE, FR, ES).</>
              : <>USB içinde <b className="text-[#56e5a9]">TR ↔ EN</b> Argos modelleri kurulu ve aktif gelir. İnternet erişiminiz varken aşağıdan tek tıkla veya <b>Kurulum & İndirme → Katalog ("Çeviri Dil Paketleri")</b> üzerinden ek disk klasörüne dahi indirebilirsiniz.</>}
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {packs.map((p) => (
              <div key={p.code} className="rounded border border-[#1e293b] bg-[#0b1120] p-3 flex items-center justify-between gap-2 text-xs">
                <div>
                  <div className="font-bold text-[#f8fafc]">{p.name}</div>
                  <div className="text-[11px] text-[#94a3b8]">TR ↔ {p.code.toUpperCase()} ({isEn ? 'via EN Bridge' : 'EN Köprülü'})</div>
                </div>
                {p.installed ? (
                  <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1 font-mono text-[11px] text-[#56e5a9]">{isEn ? 'READY ✓' : 'KURULU ✓'}</span>
                ) : (
                  <button
                    disabled={Boolean(packBusy)}
                    onClick={() => installPack(p.code)}
                    className="rounded bg-[#f59e0b] px-3 py-1.5 font-bold text-[#0b1120] disabled:opacity-50"
                  >
                    {packBusy === p.code ? (isEn ? 'Installing...' : 'Kuruluyor...') : (isEn ? 'Install' : 'İndir & Kur')}
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
