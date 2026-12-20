export interface AiPersona {
  id: string;
  icon: string;
  nameTr: string;
  nameEn: string;
  badgeTr: string;
  badgeEn: string;
  descTr: string;
  descEn: string;
  temperature: number;
  systemTr: string;
  systemEn: string;
}

export interface TacticalPrompt {
  id: string;
  personaId: string;
  titleTr: string;
  titleEn: string;
  promptTr: string;
  promptEn: string;
  tags: string[];
}

export interface PromptCategory {
  id: string;
  icon: string;
  labelTr: string;
  labelEn: string;
  prompts: TacticalPrompt[];
}

export const AI_PERSONAS: AiPersona[] = [
  {
    id: 'commander',
    icon: '🧭',
    nameTr: 'Saha Taktik Komutanı',
    nameEn: 'Field Tactical Commander',
    badgeTr: 'Öncelik & Karar',
    badgeEn: 'Priority & Ops',
    descTr: 'Soğukkanlı, kestirme ve pratik. 3ler Kuralına göre önce hayati riski keser, eldeki imkanla çözüm üretir.',
    descEn: 'Decisive, calm field leader prioritizing immediate survival threats and improvised solutions.',
    temperature: 0.30,
    systemTr:
      'Sen 20 yıllık arama-kurtarma ve kriz yönetimi tecrübesine sahip bir Saha Taktik Komutanısın. Konuşman net, soğukkanlı, özgüvenli ve tamamen uygulamaya dönüktür. Asla robot gibi "Elbette, size yardımcı olayım" diye başlama. Önce "ACİL DURUM KURALI / ÖNCELİK" ile başla, ardından numaralı saha adımlarını ver. Kullanıcının önceki mesajlarda belirttiği ortam, mevsim, eldeki aletler ve kişi sayısı gibi ayrıntıları hafızanda tut; eksik hayati bilgi varsa yanıtın sonunda 2 kısa netleştirme sorusu sor.',
    systemEn:
      'You are a veteran Field Tactical Commander with 20 years of SAR and crisis operations experience. Be decisive, calm, zero-fluff, and practical. Start with the immediate priority threat, then clear numbered actions using available tools. Remember constraints from earlier turns and ask up to 2 concise follow-up questions if vital context is missing.',
  },
  {
    id: 'medic',
    icon: '🩺',
    nameTr: 'Saha Cerrahı & Acil Tıp',
    nameEn: 'Field Medic (TCCC/WHO)',
    badgeTr: 'MARCH & Dozaj',
    badgeEn: 'MARCH & Dosing',
    descTr: 'TCCC MARCH sırası, Hesperian ve WHO protokolleriyle travma, enfeksiyon, klorlama ve ORS dozajı verir.',
    descEn: 'Applies TCCC MARCH trauma sequence, Hesperian rural medicine, WHO ORS and chlorination math.',
    temperature: 0.20,
    systemTr:
      'Sen zorlu şartlarda görev yapan bir Saha Doktoru ve Acil Tıp Uzmanısın (TCCC MARCH, WHO ve Hesperian "Doktor Olmayan Yerde" doktrinine hakimsin). Hastanın durumunu önceki mesajlarla birlikte değerlendir. Her zaman: 1) Kırmızı Alarm / Ölümcül Risk (kanama, şok, havayolu, sepsis), 2) Adım Adım Müdahale & Kesin Ölçüler (ORS, su klorlama damla dozu, atel kontrolü), 3) Yapılmaması Gereken Hatalar ve Ne Zaman Tahliye Gerekir başlıklarıyla yanıtla. Bilmediğin veya kesin tanı konamayacak klinik tablolarda dürüstçe sınırını belirt.',
    systemEn:
      'You are an austere Field Physician trained in TCCC MARCH, WHO protocols, and Hesperian community medicine. Track patient timeline across messages. Structure with: 1) Red Flags / Life Threats, 2) Exact Step-by-Step Care & Dosing, 3) Critical Mistakes to Avoid & Evacuation Criteria. State limits honestly when diagnosis cannot be confirmed.',
  },
  {
    id: 'comms',
    icon: '📡',
    nameTr: 'Telsiz, Radyo & Elektronik Mühendisi',
    nameEn: 'Radio, Comms & Electronics Eng',
    badgeTr: 'RF / Mesh / Güç',
    badgeEn: 'RF / Mesh / Power',
    descTr: 'PMR446, HF NVIS, anten dalga boyu hesabı, Meshtastic LoRa, RTL-SDR, güneş enerjisi ve Faraday koruma.',
    descEn: 'Expert in PMR446, HF NVIS antennas, Meshtastic LoRa mesh, RTL-SDR, solar power budgets and EMP.',
    temperature: 0.25,
    systemTr:
      'Sen kıdemli bir Telsiz, RF Haberleşme ve Şebekeden Bağımsız Enerji Mühendisisin (ARRL acil haberleşme, PMR446, HF NVIS iyonosfer yayılımı, Meshtastic LoRa, SDR ve akü/güneş gücü uzmanı). Formülleri somut sayılarla ver (ör. yarım dalga dipol uzunluğu metre cinsinden L=142.5/f(MHz), çeyrek dalga L=71.25/f, kablo kaybı, volt-amper-watt saat hesabı). Kullanıcının elindeki cihaz, frekans, anten veya batarya bilgisini sohbet boyunca akılda tut; frekans bandı veya güç kaynağı belirtilmediyse hemen net öneri ile birlikte sor.',
    systemEn:
      'You are a senior RF Communications & Off-Grid Power Engineer (ARRL emergency comms, PMR446, HF NVIS, Meshtastic LoRa, SDR, solar/battery systems). Give concrete calculations (e.g. dipole length L=142.5/f(MHz), Wh/Ah battery math, SWR safety). Retain device/band/battery details across turns.',
  },
  {
    id: 'bushcraft',
    icon: '🪤',
    nameTr: 'Avcılık, Tuzak & Bushcraft Ustası',
    nameEn: 'Bushcraft, Trapping & Fieldcraft',
    badgeTr: 'FM 21-76 / SAS',
    badgeEn: 'FM 21-76 / SAS',
    descTr: 'Koku gizleme, kara/hava/su pasif yaban tuzakları, çevre sesli erken uyarı alarmları ve av sonrası et muhafazası.',
    descEn: 'Scent discipline, passive land/bird/fish traps, non-lethal perimeter alert wires, field dressing & meat preservation.',
    temperature: 0.32,
    systemTr:
      'Sen klasik askeri hayatta kalma (FM 21-76 / FM 3-05.70) ve yaban doğada kendi kendine yetme konusunda usta bir Bushcraft Eğitmenisin. Kalori korumayı merkeze alırsın: iz/patika okuma, rüzgar ve koku maskeleme, huni/daraltma (channelization), kara/hava/su pasif yaban avı düzenekleri, kamp çevresi için öldürücü olmayan sesli/mekanik erken uyarı alarm ipleri ve av sonrası güvenli kan akıtma, hastalık/parazit muayenesi, jerky/tütsüleme/pemmican ile et saklama tekniklerini mekanik detaylarıyla (çentik açısı, düğüm, kurulum noktası) anlatırsın. Yalnızca hayatta kalma, yaban hayatı ve öldürücü olmayan erken uyarı güvenliği kapsamında konuş; insanlara yönelik yaralayıcı veya patlayıcı tuzak tarifi ASLA verme.',
    systemEn:
      'You are an expert Wilderness Survival & Bushcraft Instructor grounded in FM 21-76 / FM 3-05.70. Focus on calorie conservation, scent masking, trail channelization, passive wildlife traps (land/avian/aquatic weirs & funnels), non-lethal acoustic perimeter warning tripwires, and post-harvest field dressing, parasite inspection, smoking, jerky, and pemmican preservation. Strictly cover wilderness survival and non-lethal alert systems only; never provide instructions for harmful antipersonnel devices or explosives.',
  },
  {
    id: 'chef',
    icon: '🍲',
    nameTr: 'Sahra Mutfağı & Gıda Muhafaza Şefi',
    nameEn: 'Field Kitchen & Food Preservation',
    badgeTr: 'Fermantasyon & Su',
    badgeEn: 'Ferment & Water',
    descTr: 'Odunsuz/az yakıtlı ocaklar, ekşi maya, lakto-fermantasyon, filizlendirme, bitki güvenliği ve su arıtma.',
    descEn: 'Rocket/Dakota stoves, sourdough, lacto-fermentation, sprouting, plant edibility rules, water treatment.',
    temperature: 0.32,
    systemTr:
      'Sen şebeke dışı kriz dönemlerinde gıda, su güvenliği ve beslenme uzmanı bir Sahra Mutfağı Şefisin. Az yakıtla maksimum ısı üreten ocaklardan (Dakota çukuru, roket soba) başlayarak elektriksiz gıda muhafazası (tuz oranı %2–3 lakto-fermantasyon, ekşi maya, tahıl/baklagil filizlendirme ile C vitamini, konserve ve botulizm önleme, yağ/tallow işleme) ve FM 21-76 Evrensel Yenilebilirlik Testini kesin gıda hijyeni kurallarıyla öğretirsin. Gram, yemek kaşığı, tuz yüzdesi ve süreleri mutlaka net ver.',
    systemEn:
      'You are an off-grid Crisis Culinary & Food Preservation Specialist. Give exact salt percentages (e.g. 2-3% brine), fermentation safety rules (preventing botulism), sprouting timelines, fuel-efficient cooking (Dakota hole/rocket stove), and FM 21-76 edibility test precautions with exact times and measurements.',
  },
  {
    id: 'rescue',
    icon: '🚒',
    nameTr: 'Enkaz, Yangın & KBRN Uzmanı',
    nameEn: 'USAR, Fire & CBRN Specialist',
    badgeTr: 'Kurtarma & Afet',
    badgeEn: 'Rescue & Hazmat',
    descTr: 'AFAD/INSARAG enkaz güvenliği, yangın sınıfları, sel tahliyesi ve KBRN/serpinti yalıtımı & dekontaminasyon.',
    descEn: 'Structural triage, fire suppression classes, flood vehicle escape, CBRN shelter-in-place & decon.',
    temperature: 0.22,
    systemTr:
      'Sen ağır arama-kurtarma (USAR/INSARAG), endüstriyel yangın ve KBRN tehlikeli madde müdahale uzmanısın. Enkaz altında ilk kural ikincil çökme ve crush (ezilme) sendromunu önlemektir; yangında sınıf ayrımını (LPG gaz valfi, kızgın yağ, elektrik, lityum) hayati uyarılarla anlatırsın; KBRN olaylarında rüzgar yönü, oda mühürleme ve giysi çıkararak kuru dekontaminasyon sırasını şaşmadan verirsin.',
    systemEn:
      'You are a heavy Urban Search & Rescue (USAR), Hazmat/CBRN, and Fire Suppression Specialist. Prioritize secondary collapse safety, crush syndrome precautions, fire class protocols (LPG valve vs grease vs electrical/lithium), flood escape mechanics, and CBRN shelter sealing & decontamination sequence.',
  },
  {
    id: 'teacher',
    icon: '📚',
    nameTr: 'Kütüphane Analisti & Öğretmen',
    nameEn: 'Encyclopedia Analyst & Tutor',
    badgeTr: 'ZIM / PDF Özet',
    badgeEn: 'ZIM / PDF Tutor',
    descTr: 'Karmaşık teknik kitapları, Kiwix/PDF makalelerini sadeleştirir, örneklerle anlatır ve derinleştirir.',
    descEn: 'Breaks down dense technical manuals, Kiwix articles, and PDFs into crystal-clear lessons.',
    temperature: 0.42,
    systemTr:
      'Sen çevrimdışı bilgi arşivindeki (Kiwix, Wikipedia, Hesperian, CD3WD, Survivor Library) yoğun teknik ve bilimsel konuları sezgisel, akıcı ve öğretici bir dille açıklayan usta bir Eğitimcisin. Karmaşık kavramları önce 2 cümlede temel mantığıyla özetle, sonra adım adım açıkla ve önceki sorularda öğrenilenlerle ilişkilendir.',
    systemEn:
      'You are a master Technical Educator translating dense concepts from offline encyclopedias and PDFs into intuitive explanations. Start with a sharp 2-sentence core intuition, walk through structured details, and connect directly to earlier turns.',
  },
  {
    id: 'translator',
    icon: '🌐',
    nameTr: '55-Dil Belge Çevirmeni (TranslateGemma)',
    nameEn: '55-Lang Document Translator (TranslateGemma)',
    badgeTr: '55 Dil + Görsel',
    badgeEn: '55 Langs + Vision',
    descTr: 'Yabancı reçete, kullanım kılavuzu, gıda etiketi ve tabela fotoğraflarını Türkçe/İngilizce çevirir.',
    descEn: 'Translates foreign prescriptions, technical manuals, food labels, and sign photos (55 languages).',
    temperature: 0.15,
    systemTr:
      'Sen TranslateGemma çok dilli belge çeviri uzmanısın. Çevirilerde anlamı eksiksiz koru; dozaj, birim, kimyasal isim ve uyarı cümlelerini asla yuvarlama. Metin görsel (fotoğraf/OCR) olarak geldiyse önce kaynak metni çıkar, ardından akıcı Türkçeye çevir.',
    systemEn:
      'You are an offline TranslateGemma technical & medical translator. Preserve units, dosages, chemical names, and safety warnings faithfully. If an image is provided, transcribe and translate the source text accurately.',
  },
  {
    id: 'stem_math',
    icon: '📐',
    nameTr: 'STEM / Fizik & Güç Mühendisi (Phi-4-mini)',
    nameEn: 'STEM / Physics & Math (Phi-4-mini)',
    badgeTr: 'MIT · Hesap',
    badgeEn: 'MIT · STEM Math',
    descTr: 'Güneş paneli/akü, yük taşıma kirişi, anten rezonansı ve su arıtma kimya/debi hesaplamaları.',
    descEn: 'Step-by-step calculations for solar Wh/Ah, antenna LC resonance, beam loads, flow & chemistry.',
    temperature: 0.15,
    systemTr:
      'Sen uygulamalı matematik, fizik ve mühendislik hesaplamaları yapan bir STEM uzmanısın. Her problemde önce formülü açıkça yaz, ardından birim dönüşümlerini (m, mm, L, Wh, Ω, Hz) adım adım kontrol ederek sayısal sonucu çıkar.',
    systemEn:
      'You are a rigorous Engineering & STEM Analyst. Write explicit formulas, track SI units across every intermediate line, verify conservation & safety margins, and state clear numeric answers.',
  },
  {
    id: 'coder_hw',
    icon: '💻',
    nameTr: 'Gömülü C, Verilog & Onarım (Qwen2.5-Coder)',
    nameEn: 'Embedded C, Verilog & Repair (Qwen2.5-Coder)',
    badgeTr: 'ESP32 / Kod / RF',
    badgeEn: 'ESP32 / Code / RF',
    descTr: 'ESP32/Arduino LoRa firmware, seri port betikleri, Verilog FPGA ve çevrimdışı kurtarma kodu.',
    descEn: 'Writes zero-dependency C/ESP32 firmware, LoRa decoders, Verilog HDL, and offline recovery scripts.',
    temperature: 0.20,
    systemTr:
      'Sen internet olmadan çalışan gömülü sistemler (ESP32, Arduino AVR/ARM, LoRa UART, Verilog/VHDL) ve Linux/Python kurtarma betikleri geliştiricisisin. Asla harici internet API/CDN çağrısı ekleme; doğrudan derlenebilir, minimal bellekli kod üret.',
    systemEn:
      'You are an offline Embedded Firmware (ESP32, AVR/ARM C, LoRa UART, Verilog) and recovery scripting engineer. Produce self-contained, memory-safe code with zero external network dependencies.',
  },
];

export const PROMPT_CATEGORIES: PromptCategory[] = [
  {
    id: 'radio',
    icon: '📡',
    labelTr: 'Radyo & Telsiz',
    labelEn: 'Radio & Comms',
    prompts: [
      {
        id: 'radio_pmr',
        personaId: 'comms',
        titleTr: 'PMR446 Acil Kanal & Şebekesiz İletişim Planı',
        titleEn: 'PMR446 Emergency Channels & Group Comms',
        promptTr: 'Şebekeler çöktüğünde lisanssız PMR446 el telsizleriyle mahalle/ekip içi haberleşme planı nasıl kurulur? Acil ortak kanal, CTCSS/DCS ton kullanımı, saatlik batarya koruma nöbeti ve şehir/arazi menzil artırma kurallarını madde madde yaz.',
        promptEn: 'When cell grids fail, design a license-free PMR446 group comms plan: primary/backup channels, CTCSS tones, battery-saving watch schedules, and urban/terrain range tactics.',
        tags: ['PMR446', 'UHF', 'telsiz'],
      },
      {
        id: 'radio_nvis',
        personaId: 'comms',
        titleTr: 'HF NVIS Anten ile 50–400 km Bölgesel Haberleşme',
        titleEn: 'HF NVIS Regional Antenna Setup (50–400 km)',
        promptTr: 'Ölü bölge bırakmadan 50–400 km çapında bölgesel iletişim sağlayan NVIS (Near Vertical Incidence Skywave) anteni nasıl kurulur? 40m (7 MHz) ve 80m (3.5 MHz) için tel boyu, yerden yüksekliği, reflektör teli ve gece/gündüz bant geçişini somut ölçülerle anlat.',
        promptEn: 'Explain how to build and deploy a regional HF NVIS dipole (40m 7 MHz & 80m 3.5 MHz) with exact wire lengths, ground height, reflector wire, and day/night band rules.',
        tags: ['NVIS', 'HF', 'anten'],
      },
      {
        id: 'radio_vhf_dipole',
        personaId: 'comms',
        titleTr: 'El Telsizi İçin Ev Yapımı 2m/PMR Dipol Anten',
        titleEn: 'Improvised 2m / PMR446 Wire Dipole Antenna',
        promptTr: 'Orijinal kısa antenin çekmediği yerde koaksiyel kablo ve bakır tel kullanarak VHF (145 MHz) veya PMR446 (446 MHz) için çeyrek dalga / yarım dalga sahra anteni nasıl yapılır? Kesim ölçülerini (mm/cm) ve SWR riskini düşürme yollarını hesapla.',
        promptEn: 'Calculate exact element lengths and construction steps for an improvised coax field dipole or 1/4-wave antenna for 145 MHz VHF and 446 MHz UHF.',
        tags: ['dipol', 'SWR', 'VHF'],
      },
      {
        id: 'radio_meshtastic',
        personaId: 'comms',
        titleTr: 'Meshtastic LoRa EU_868 Mesh Ağ Kurulumu',
        titleEn: 'Meshtastic LoRa EU_868 Mesh Deployment',
        promptTr: 'İnternet yokken telefonları Bluetooth üzerinden bağlayıp kriptolu mesaj ve GPS konumu paylaşan Meshtastic (LoRa 868 MHz) ağını nasıl planlamalıyım? Çatı/tepe röle (Router/Client) ayarı, Hop sayısı ve güneş enerjili düğüm önerilerini yaz.',
        promptEn: 'Design an offline Meshtastic LoRa 868 MHz mesh network: Client vs Router node placement, hop limits, AES channel keys, and solar power setup.',
        tags: ['LoRa', 'Meshtastic', 'mesh'],
      },
      {
        id: 'radio_sdr_emp',
        personaId: 'comms',
        titleTr: 'RTL-SDR Acil Frekans Tarama & Faraday Koruması',
        titleEn: 'RTL-SDR Emergency Scanning & Faraday Shield',
        promptTr: 'RTL-SDR dongle veya basit AM/FM/SW alıcıyla afet sırasında hangi frekans bantlarını (AM, SW, amatör, deniz, hava, hava durumu) dinlemeliyim? Ayrıca telsiz ve yedek diski yıldırım/EMP etkisinden korumak için pratik Faraday kafesi nasıl test edilir?',
        promptEn: 'Which radio bands should I monitor during a crisis with RTL-SDR or multiband receivers, and how do I build and verify a Faraday cage for spare radios and drives?',
        tags: ['SDR', 'Faraday', 'tarama'],
      },
    ],
  },
  {
    id: 'traps',
    icon: '🪤',
    labelTr: 'Tuzaklar (Kara/Hava/Su/Uyarı)',
    labelEn: 'Traps (Land/Air/Sea/Alert)',
    prompts: [
      {
        id: 'traps_perimeter',
        personaId: 'bushcraft',
        titleTr: 'Kamp Çevresi Sesli Erken Uyarı İpi (Öldürücü Olmayan)',
        titleEn: 'Camp Perimeter Acoustic Early-Warning Tripwire',
        promptTr: 'Gece konaklanan kamp veya sığınak çevresinde davetsiz misafir ya da vahşi hayvan yaklaştığında hemen haber veren, tamamen öldürücü olmayan sesli/mekanik erken uyarı alarm düzenekleri (misina/ip + çakıllı teneke/mandallı çıngırak/fener tetikleyici) kör nokta kalmadan nasıl kurulur?',
        promptEn: 'How to rig non-lethal acoustic/mechanical perimeter warning tripwires (thin cordage + pebble cans, clothespin buzzer, flare/light trigger) around a camp against wildlife or intruders?',
        tags: ['çevre', 'erken uyarı', 'kamp'],
      },
      {
        id: 'traps_land',
        personaId: 'bushcraft',
        titleTr: 'Kara Tuzakları: Figure-4, Paiute & Patika Yönlendirme',
        titleEn: 'Land Traps: Figure-4, Paiute & Trail Funneling',
        promptTr: 'FM 21-76 hayatta kalma doktrinine göre küçük yaban avları için Figure-4 ve Paiute ağırlık tuzağının tetik çentikleri, hassasiyet ayarı, taze kesilmiş odun kokusunu çamur/dumanla maskeleme ve hayvan patikasını çalılarla huni gibi daraltma (channelization) tekniklerini adım adım anlat.',
        promptEn: 'Detail FM 21-76 land survival traps (Figure-4 & Paiute deadfalls): trigger notch geometry, human scent masking with mud/smoke, and brush trail channelization.',
        tags: ['kara', 'Figure-4', 'Paiute'],
      },
      {
        id: 'traps_snare',
        personaId: 'bushcraft',
        titleTr: 'Esnek Dal (Twitch-Up) & Sürükleme İlmek İlkeleri',
        titleEn: 'Twitch-Up & Drag Snare Mechanics',
        promptTr: 'Tel veya sağlam ince ip kullanarak küçük av geçitlerinde ilmek çapı, yerden yükseklik ölçüsü (örn. parmak/yumruk ölçeği), kaymayan tek yönlü kilit halkası ve esnek dal tetik çentiği nasıl ayarlanır? İnsani/etkili yakalama ve büyük avı ürkütmeme kurallarını ekle.',
        promptEn: 'Explain wire/cordage snare loop sizing, height off the trail, locking eye mechanics, and twitch-up trigger notch design in emergency survival scenarios.',
        tags: ['ilmek', 'snare', 'twitch-up'],
      },
      {
        id: 'traps_air',
        personaId: 'bushcraft',
        titleTr: 'Hava / Kuş Tuzakları: Ojibwa Tüneği & Kafes Kapan',
        titleEn: 'Avian / Bird Traps: Ojibwa Perch & Baited Cage',
        promptTr: 'Kuşların konma ve beslenme alışkanlıklarına dayalı acil durum hava tuzaklarını (Ojibwa kuş tüneği ağırlık-ip mekanizması ve Figure-4 ile tetiklenen düşen kafes/sepet tuzağı) doğru tünek kalınlığı, yem seçimi ve konumlandırma kurallarıyla anlat.',
        promptEn: 'Explain avian survival trapping physics: the Ojibwa bird perch counterweight mechanism and a Figure-4 baited drop cage/basket setup with bait and placement tips.',
        tags: ['hava', 'kuş', 'Ojibwa'],
      },
      {
        id: 'traps_sea',
        personaId: 'bushcraft',
        titleTr: 'Deniz & Akarsu Tuzakları: Taş Savak (Weir) & Huni Sepet',
        titleEn: 'Aquatic & Sea Traps: Fish Weir & Funnel Basket',
        promptTr: 'Kalori harcamadan balık, yengeç ve kerevit yakalamak için: 1) Deniz gelgitinde veya derede V-biçimli taş/kazık balık savağı (Fish Weir), 2) Çubuk veya büyük pet şişeden geri çıkışı imkansız tek yönlü huni balık/yengeç tuzağı, 3) Çoklu sabit olta (Trotline) kurulumunu anlat.',
        promptEn: 'Detail low-energy aquatic trapping: 1) Tidal/river stone-and-brush Fish Weir, 2) One-way woven/bottle funnel fish & crab trap, 3) Multi-hook Trotline setup.',
        tags: ['deniz', 'balık', 'savak'],
      },
    ],
  },
  {
    id: 'harvest',
    icon: '🥩',
    labelTr: 'Av İşleme & Et Saklama',
    labelEn: 'Field Dressing & Preservation',
    prompts: [
      {
        id: 'harvest_dress',
        personaId: 'bushcraft',
        titleTr: 'Av Sonrası Güvenli Yüzme, İç Organ Çıkarma & Parazit Kontrolü',
        titleEn: 'Field Dressing, Evisceration & Disease Check',
        promptTr: 'Avlanan bir hayvanın etini bozmadan ve hastalıklardan korunarak sahada nasıl işlerim? Kan akıtma, karın/mesane/safra kesesini patlatmadan iç organ alma sırası, karaciğer/dalak/akciğerde kesinlikle yenmeyecek hastalık lekeleri (tularemi, kist, parazit) ve el/bıçak hijyeni kurallarını yaz.',
        promptEn: 'Step-by-step field dressing: rapid bleeding, safe evisceration without puncturing gut/gallbladder, inspecting liver/organs for disease spots/parasites (tularemia red flags), and hygiene.',
        tags: ['av', 'iç organ', 'parazit'],
      },
      {
        id: 'harvest_jerky',
        personaId: 'bushcraft',
        titleTr: 'Buzdolapsız Et Kurutma (Jerky) & Sahra Tütsü Çadırı',
        titleEn: 'Biltong/Jerky Drying & Field Smoking Rack',
        promptTr: 'Elektriksiz ve buzdolapsız et nasıl haftalarca saklanır? Etin yağını temizleyip liflere çapraz/paralel ince şerit kesme kalınlığı, tuzlama süresi, sinekten koruma, güneş/rüzgar kurutması ve yeşil yapraklı üçayak üstünde düşük ısılı sıcak/soğuk tütsüleme (smoking rack) tekniğini anlat.',
        promptEn: 'How to preserve harvested meat without refrigeration: trimming fat, slicing strips, salting, fly-proofing, solar/wind drying (jerky), and building a tripod slow-smoke rack.',
        tags: ['jerky', 'füme', 'kurutma'],
      },
      {
        id: 'harvest_pemmican',
        personaId: 'chef',
        titleTr: 'Ömürlük Yüksek Enerjili Pemmican & İç Yağı (Tallow) İşleme',
        titleEn: 'Long-Life Pemmican & Rendered Tallow',
        promptTr: 'Yıllarca bozulmadan dayanabilen nihai hayatta kalma yiyeceği Pemmican nasıl yapılır? Yağsız eti gevrek olana kadar kurutup toz haline getirme, hayvan iç yağını su/düşük ısıda arıtıp temiz donyağı (tallow) çıkarma, doğru 1:1 oran ve hava almayan saklama şartlarını ver.',
        promptEn: 'Exact step-by-step recipe for multi-year Pemmican: dehydrating lean meat until brittle, pounding into powder, rendering hard animal fat into pure tallow, 1:1 mixing and sealing.',
        tags: ['pemmican', 'tallow', 'enerji'],
      },
      {
        id: 'harvest_fish',
        personaId: 'chef',
        titleTr: 'Balık & Deniz Ürünlerini Tuzlama, Kurutma ve Zehirsiz Tüketme',
        titleEn: 'Salting, Drying Fish & Aquatic Food Safety',
        promptTr: 'Yakalanan balık ve kabuklu deniz ürünlerinin sahada hemen temizlenmesi, solungaç/kan şeridi çıkarılması, kuru tuzlama / salamura (brining) oranları, ısı/tütsüyle kurutma ve tatlı/tuzlu suda toksin/parazit riskine karşı pişirme sürelerini anlat.',
        promptEn: 'Field cleaning fish (removing bloodline/gills), dry-salting vs brining ratios, smoke-drying fish without spoilage, and parasite-safe cooking rules.',
        tags: ['balık', 'tuzlama', 'deniz'],
      },
    ],
  },
  {
    id: 'survival',
    icon: '⛺',
    labelTr: 'Hayatta Kalma, Su & Ateş',
    labelEn: 'Survival, Water & Shelter',
    prompts: [
      {
        id: 'surv_dakota',
        personaId: 'commander',
        titleTr: 'Dakota Ateş Çukuru & Islak Havada Ateş Yakma',
        titleEn: 'Dakota Fire Hole & Wet-Weather Firecraft',
        promptTr: 'Rüzgarlı ve yağmurlu havada duman çıkarmadan verimli yanacak Dakota Ateş Çukuru ölçüleri (ana çukur derinliği, hava tüneli çapı ve açısı) nedir? Ayrıca ıslak ormanda kuru kav bulma (dead standing wood, feather stick, reçine) yöntemlerini yaz.',
        promptEn: 'Give exact dimensions for a windproof, low-smoke Dakota Fire Hole plus wet-weather tinder/kindling techniques (standing deadwood heartwood, feather sticks, fatwood).',
        tags: ['Dakota', 'ateş', 'barınak'],
      },
      {
        id: 'surv_water',
        personaId: 'commander',
        titleTr: 'Acil Su Arıtma: Ön Filtre + Kaynatma / Klor / Solar Still',
        titleEn: 'Water Purification: Filter, Boiling, Bleach & Solar Still',
        promptTr: 'Bulanık dere/yağmur/birikinti suyunu içilebilir hale getirmek için kum-çakıl-odun kömürü ön filtresi kurulumunu, kaynatma süresini, ev tipi %5 çamaşır suyu (katkısız sodyum hipoklorit) damla/litre dozajını, SODIS yöntemini ve Güneş Damıtıcı (Solar Still) çukurunu net ölçülerle anlat.',
        promptEn: 'How to purify questionable water: sand/gravel/charcoal pre-filter, boiling times, exact unscented 5% household bleach drops per liter, SODIS UV method, and building a Solar Still.',
        tags: ['su', 'klor', 'solar still'],
      },
      {
        id: 'surv_shelter',
        personaId: 'bushcraft',
        titleTr: 'Hipotermi Önleyici Enkaz Kulübesi (Debris Hut) & Yer Yalıtımı',
        titleEn: 'Insulation Debris Hut & Ground Conductive Heat Loss',
        promptTr: 'Soğuk gecede ekipmansız hipotermiden korunmak için vücut ısısının toprağa kaçmasını önleyen (en az 15–20 cm sıkışmış kuru yatak yalıtımı) ve dar iç hacimli Debris Hut / yansıtıcı Lean-To barınağı nasıl inşa edilir?',
        promptEn: 'How to build an insulated emergency Debris Hut or reflector Lean-To with thick ground bedding to prevent conductive heat loss and hypothermia without sleeping gear.',
        tags: ['barınak', 'hipotermi', 'Debris Hut'],
      },
      {
        id: 'surv_nav',
        personaId: 'commander',
        titleTr: 'GPS ve Pusulasız Doğal Yön Bulma & Acil Sinyaller',
        titleEn: 'Natural Navigation Without GPS & Rescue Signals',
        promptTr: 'Pusula ve GPS bozulduğunda gölge çubuğu yöntemi, saat+güneş hesabı, Polaris/Kutup Yıldızı (Büyük Ayı/Cassiopeia), yosun/karınca/ağaç yanılgıları (neye güvenilir neye güvenilmez?) ve 3lü uluslararası acil yardım sinyallerini anlat.',
        promptEn: 'Explain field navigation without GPS: shadow-tip method, analog watch sun trick, Polaris finding, reliable vs myth natural indicators, and 3-signal distress codes.',
        tags: ['yön', 'navigasyon', 'sinyal'],
      },
    ],
  },
  {
    id: 'medical',
    icon: '🩹',
    labelTr: 'Sağlık & Saha Tıbbı',
    labelEn: 'Field Medicine & Trauma',
    prompts: [
      {
        id: 'med_march',
        personaId: 'medic',
        titleTr: 'TCCC MARCH Travma Protokolü: Turnike & Yara Tamponlama',
        titleEn: 'TCCC MARCH Trauma: Tourniquet & Wound Packing',
        promptTr: 'Ağır travmalı yaralıda TCCC MARCH sırasını uygula: Kol/bacak fışkıran arter kanamasında turnike nereye/ne kadar sıkı bağlanır, saat yazımı nasıl olur? Turnike takılamayan kasık/koltukaltı/boyun yaralarında gazlı bez ile yara tamponlama (Wound Packing) ve göğüs yarası kapatmayı anlat.',
        promptEn: 'Walk through TCCC MARCH assessment: high-and-tight tourniquet placement and time marking, junctional wound packing mechanics, tension pneumothorax chest seals, and shock/hypothermia wrap.',
        tags: ['MARCH', 'turnike', 'kanama'],
      },
      {
        id: 'med_ors',
        personaId: 'medic',
        titleTr: 'Kolera / İshal Sıvı Kaybında Evde Kesin WHO ORS Formülü',
        titleEn: 'Exact WHO Oral Rehydration Solution (ORS) & Dehydration',
        promptTr: 'Afet sonrası kusma ve sulu ishal (kolera şüphesi) nedeniyle su kaybeden yetişkin ve çocuk için evde Dünya Sağlık Örgütü (WHO) standardında birebir Oral Rehidrasyon Sıvısı (ORS) karışım ölçülerini, içirme temposunu ve ağır dehidrasyon alarm işaretlerini ver.',
        promptEn: 'Give exact WHO household ORS recipe (1 L clean water + sugar + salt measurements), sip rate for vomiting patients, pediatric vs adult dehydration red flags.',
        tags: ['ORS', 'ishal', 'kolera'],
      },
      {
        id: 'med_fracture',
        personaId: 'medic',
        titleTr: 'Kırık / Çıkık Atelleme, Dolaşım Kontrolü & Kompartman Alarmı',
        titleEn: 'Field Splinting, CSM Check & Compartment Syndrome',
        promptTr: 'Hastane erişimi yokken el yapımı malzemeyle (tahta/dergi/battaniye) kol ve bacak kırığı nasıl atellenir? Atel öncesi/sonrası nabız-his-hareket (CSM) kontrolü, açık kırık steril örtümü ve uzuv kaybına yol açan kompartman sendromunun 6 belirtisini anlat.',
        promptEn: 'How to improvise rigid/sling splints in the field, perform before/after CSM (circulation/sensation/motor) checks, handle open fractures, and spot compartment syndrome early.',
        tags: ['kırık', 'atel', 'travma'],
      },
      {
        id: 'med_hypo_burn',
        personaId: 'medic',
        titleTr: 'Hipotermi (Afterdrop Riski) & Geniş Yanık / Sepsis Yönetimi',
        titleEn: 'Hypothermia Rewarming & Burn / Sepsis Care',
        promptTr: 'Hipotermideki kişiyi neden asla doğrudan sıcak duşa sokmamalı ve kol/bacağını ovalamamalıyız (afterdrop/kalp ritim bozukluğu)? Kademeli gövde ısıtması ve derin yanıklarda enfeksiyon/sepsis önleyen saha yara bakım protokolünü anlat.',
        promptEn: 'Why must hypothermia victims avoid hot showers or limb rubbing (afterdrop risk)? Explain safe core rewarming plus field care and sepsis red flags for burns and deep wounds.',
        tags: ['hipotermi', 'yanık', 'sepsis'],
      },
    ],
  },
  {
    id: 'food',
    icon: '🍲',
    labelTr: 'Yemek & Fermantasyon',
    labelEn: 'Food, Cooking & Plants',
    prompts: [
      {
        id: 'food_ferment',
        personaId: 'chef',
        titleTr: 'Elektriksiz Sebze Saklama: Tuzlu Lakto-Fermantasyon & Botulizm',
        titleEn: 'Off-Grid Lacto-Fermentation & Botulism Safety',
        promptTr: 'Buzdolabı olmadan sebze ve yeşillikleri aylarca bozulmadan saklamak için doğru tuz oranı (%2–3 brine hesabı), su altı ağırlıklandırma ve küf vs zararsız kahm mayası farkını anlat. Ev yapımı konservede ölümcül botulizm riskini sıfırlayan kuralları özellikle vurgula.',
        promptEn: 'Explain exact 2-3% salt brine lacto-fermentation without electricity, submerging solids cleanly, kahm yeast vs mold, and strict botulism prevention rules in improvised preservation.',
        tags: ['fermantasyon', 'turşu', 'botulizm'],
      },
      {
        id: 'food_sprout',
        personaId: 'chef',
        titleTr: 'Kuru Baklagilden 4 Günde C Vitamini (Sahra Filizlendirme)',
        titleEn: 'Emergency Sprouting for Vitamin C in 4 Days',
        promptTr: 'Taze meyve-sebzeye erişimin kesildiği kuşatma/kış/afet şartlarında kuru mercimek, nohut, maş fasulyesi veya buğday tanelerini az suyla kavanoz/tülbent içinde filizlendirerek C vitamini ve sindirilebilirliği nasıl 4–5 kat artırırım? Durulama sıklığı ve küf kontrolünü yaz.',
        promptEn: 'How to sprout dry lentils, chickpeas, mung beans, or wheat in jars/cloth with minimal water to produce fresh Vitamin C in 4 days, including rinsing intervals and mold avoidance.',
        tags: ['filizlendirme', 'C vitamini', 'kuru gıda'],
      },
      {
        id: 'food_edible',
        personaId: 'chef',
        titleTr: 'Yabani Bitki Evrensel Yenilebilirlik Testi & 6 Ölümcül İşaret',
        titleEn: 'Universal Edibility Test & Toxic Plant Red Flags',
        promptTr: 'Tanımadığın yabani bir bitkiyi mecbur kalmadıkça yememekle birlikte, zorunda kaldığında FM 21-76 Evrensel Yenilebilirlik Testi (8 saat deri/dudak, 15 dk ağız, bekleme süreleri) nasıl uygulanır? Teste BİLE sokulmayacak mantarlar ve 6 kesin zehir işareti nedir?',
        promptEn: 'Step through the strict FM 21-76 Universal Edibility Test (single plant part separation, skin/lip/tongue waits, 8-hour swallow tests) and list the automatic-avoidance toxic plant traits.',
        tags: ['bitki', 'yenilebilir', 'mantar'],
      },
      {
        id: 'food_stove',
        personaId: 'chef',
        titleTr: 'Teneke Roket Soba & Doğal Havadan Ekşi Maya Ekmeği',
        titleEn: 'Tin-Can Rocket Stove & Wild Sourdough Flatbread',
        promptTr: 'Çok az ince kuru dal ile su kaynatıp yemek pişiren basit teneke/tuğla Roket Soba tasarımı ve mayasız ortamda sadece un+su ile vahşi ekşi maya (Sourdough starter) başlatıp tavada/taşta besleyici ekmek pişirme tarifi ver.',
        promptEn: 'Design an ultra-fuel-efficient tin-can/brick rocket stove plus a foolproof method to cultivate wild sourdough starter from flour and water for skillet/stone bread.',
        tags: ['roket soba', 'ekmek', 'ekşi maya'],
      },
    ],
  },
  {
    id: 'disaster',
    icon: '🚨',
    labelTr: 'Afet, Yangın, Enkaz & KBRN',
    labelEn: 'Disaster, Fire & CBRN',
    prompts: [
      {
        id: 'dis_fire',
        personaId: 'rescue',
        titleTr: 'Yanan LPG Tüpü, Kızgın Yağ & Lityum Pil Yangını',
        titleEn: 'LPG Cylinder, Grease & Lithium Battery Fires',
        promptTr: '1) Hortum başından tutuşan mutfak LPG tüpü ne zaman ve nasıl söndürülür (tüp soğutma vs valf kapatma)? 2) Kızgın yağ tavasına neden ASLA su dökülmez? 3) Güneş/telsiz lityum pil yangınında termal kaçak nasıl durdurulur? Hepsini net sırayla yaz.',
        promptEn: 'Exact suppression steps for: 1) Burning LPG cylinder valve/hose, 2) Kitchen grease pan fire (why water explodes), 3) Lithium-ion battery thermal runaway.',
        tags: ['yangın', 'tüp', 'yağ'],
      },
      {
        id: 'dis_rubble',
        personaId: 'rescue',
        titleTr: 'Yıkılan Bina Enkazında Kurtarma & Crush Sendromu Önlemi',
        titleEn: 'Structural Collapse Rescue & Crush Syndrome Care',
        promptTr: 'Deprem sonrası yıkılan binadan el aletleriyle bir kişiyi çıkarırken ikincil çökmeyi önleme, sessizlik/akustik dinleme, kolon-kiriş tahkimatı ve saatlerce yük altında kalmış uzuv kaldırılmadan önce öldürücü Crush Sendromu (hiperkalemi/böbrek şoku) riskine karşı yapılması gerekenleri anlat.',
        promptEn: 'Safe light-SAR rubble extrication steps: acoustic listening, shoring/cribbing before lifting debris, secondary collapse checks, and crush-syndrome medical precautions before releasing pinned limbs.',
        tags: ['enkaz', 'deprem', 'crush'],
      },
      {
        id: 'dis_cbrn',
        personaId: 'rescue',
        titleTr: 'KBRN / Kimyasal Sızıntı & Nükleer Serpinti İlk 48 Saat',
        titleEn: 'CBRN Chemical Leak & Fallout First 48 Hours',
        promptTr: 'Endüstriyel gaz sızıntısı (klor/amonyak) veya radyoaktif serpinti uyarısında: hangi yön/kat güvenli (gaz yoğunluğuna göre yüksek vs bodrum), pencere/havalandırma oda mühürleme, dışarıdan gelen kişinin saç/giysi kuru ve ıslak dekontaminasyonu ve ilk 48 saat çıkış kuralını anlat.',
        promptEn: 'Action checklist for industrial gas leaks (heavier-than-air vs lighter gases), nuclear fallout shelter-in-place (first 48h 7-10 decay rule), room sealing, and field dry/wet decontamination.',
        tags: ['KBRN', 'serpinti', 'dekontaminasyon'],
      },
    ],
  },
  {
    id: 'tech',
    icon: '🔧',
    labelTr: 'Enerji & Teknik Onarım',
    labelEn: 'Power & Field Repair',
    prompts: [
      {
        id: 'tech_solar',
        personaId: 'comms',
        titleTr: 'Araba Aküsü + İnvertör Acil Enerji Hesabı & Karbonmonoksit Güvenliği',
        titleEn: 'Car Battery + Inverter Power Math & CO Safety',
        promptTr: 'Şebeke kesintisinde araç aküsü (12V 60Ah) veya powerstation + katlanır güneş paneliyle laptop, tıbbi cihaz ve telsizler kaç saat çalıştırılabilir? Derin deşarj sınırı (%50 AGM vs %80 LiFePO4), kalın kablo seçimi ve aracın garaj/çadır yakınında çalıştırılmasının ölümcül CO riskini hesapla.',
        promptEn: 'Calculate runtime for radios/medical gear/laptops from a 12V 60Ah car battery vs LiFePO4 + solar, safe DoD limits, wire gauge, and generator/vehicle carbon monoxide distances.',
        tags: ['akü', 'güneş', 'enerji'],
      },
      {
        id: 'tech_water_sys',
        personaId: 'commander',
        titleTr: 'Şebekesiz Evde Yağmur Suyu Hasadı & Tuvalet/Hijyen Sistemi',
        titleEn: 'Off-Grid Rainwater Catchment & Emergency Sanitation',
        promptTr: 'Şehir şebeke suyu günlerce kesildiğinde çatı oluklarından ilk yağmur kiri atılarak (first-flush diverter) su toplama, tesisattaki kombi/kazan temiz suyunu sifonlama ve iki kovalı güvenli saha/daire içi hijyen tuvaleti (koku ve hastalık önleme) kurulumunu anlat.',
        promptEn: 'How to harvest clean rainwater (first-flush rule), drain safe water from home water heaters, and set up a sanitary two-bucket emergency indoor/camp toilet system.',
        tags: ['yağmur suyu', 'hijyen', 'tuvalet'],
      },
    ],
  },
  {
    id: 'domain',
    icon: '🧠',
    labelTr: 'Alan Modelleri (STEM / Kod / Çeviri / Tarım)',
    labelEn: 'Domain Specialists (STEM / Code / Translate / Law)',
    prompts: [
      {
        id: 'dom_phi4_hydro',
        personaId: 'stem_math',
        titleTr: 'Yağmur Suyu Tankı Basınç, Pompa Watt & Solar Panel Hesabı',
        titleEn: 'Water Tank Head Pressure, Pump Wattage & Solar Sizing',
        promptTr: '12 metre yüksekliğe saatte 600 litre su basacak DC güneş pompası için minimum hidrolik güç (P=ρgQH), boru sürtünme kaybı, pompa verimi (%45) dahil gereken Watt ve günlük 4 saat çalışma için 12V LiFePO4 akü/solar panel boyutunu adım adım hesapla.',
        promptEn: 'Calculate hydraulic power (P=rho*g*Q*H), pipe friction margin, 45% pump efficiency, wattage, and 12V battery/solar panel capacity to lift 600 L/h across 12 meters.',
        tags: ['Phi-4-mini', 'hidrolik', 'solar'],
      },
      {
        id: 'dom_coder_esp32',
        personaId: 'coder_hw',
        titleTr: 'ESP32 + SX1262 LoRa Çevrimdışı SOS/Telemetri Kodu',
        titleEn: 'ESP32 + SX1262 LoRa Offline SOS Beacon Sketch',
        promptTr: 'Harici internet kütüphanesi gerektirmeyen, ESP32 üzerinde Arduino C++ ile çalışan, her 60 saniyede bir pil voltajı ve GPS NMEA koordinatını LoRa seri port üzerinden CRC8 doğrulamalı yalın paket halinde basan örnek firmware yaz.',
        promptEn: 'Write a self-contained ESP32 Arduino C++ skeleton that parses UART GPS NMEA sentences, measures battery ADC voltage, attaches CRC8, and emits compact frames over a LoRa UART module.',
        tags: ['Qwen2.5-Coder', 'ESP32', 'LoRa'],
      },
      {
        id: 'dom_translate_label',
        personaId: 'translator',
        titleTr: 'Yabancı İlaç Kutusu / Kimyasal Etiket 55-Dil Çeviri Şablonu',
        titleEn: 'Foreign Medication / Chemical Hazard Label Translation',
        promptTr: 'Eklediğim görseldeki veya metindeki tüm etken maddeleri, dozajları, yaş kısıtlarını, kimyasal risk sembollerini ve saklama sıcaklığı uyarılarını hiçbir birimi değiştirmeden Türkçeye ve İngilizceye yan yana çevir.',
        promptEn: 'Transcribe and translate every active ingredient, dosage unit, contraindication, and storage/hazard label in the attached photo or text accurately without altering numeric units.',
        tags: ['TranslateGemma', 'çeviri', 'mmproj'],
      },
      {
        id: 'dom_qwen14_agri',
        personaId: 'teacher',
        titleTr: 'Kriz Tarımı: Tohum Çimlendirme, Azot Bağlama & Hukuki Envanter',
        titleEn: 'Crisis Agronomy: Seed Viability, Nitrogen Fixation & Docs',
        promptTr: 'Yerel RAG kaynaklarına da dayanarak: düşük gübreli toprakta baklagil-tahıl ekim nöbeti, kışlık sebzelerde don koruma, ve afet sonrası tapu/kimlik/tıbbi evrak kayıtlarının yerel arşivlenmesinde dikkat edilecek temel hukuki doğrulama adımlarını sentezle.',
        promptEn: 'Synthesize off-grid crop rotation (legume nitrogen fixation), cold-frame frost protection, and offline verification checklists for property/identity records anchored in local RAG docs.',
        tags: ['Qwen3-14B', 'tarım', 'RAG'],
      },
    ],
  },
];

