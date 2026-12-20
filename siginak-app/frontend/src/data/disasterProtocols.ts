export interface DisasterStep {
  title: string;
  detail: string;
  critical?: boolean;
}

export interface GoBagItem {
  id: string;
  cat: 'water' | 'food' | 'med' | 'tools' | 'power' | 'docs' | 'hygiene';
  nameTr: string;
  nameEn: string;
  unitTr: string;
  unitEn: string;
  perPersonPerDay?: number;
  perPersonFixed?: number;
  fixedQty?: number;
  requiresBaby?: boolean;
  requiresPet?: boolean;
  requiresMed?: boolean;
  weightKg: number;
  whyTr: string;
  whyEn: string;
  priority: 'P1' | 'P2' | 'P3';
}

export const EARTHQUAKE_SCENARIOS: Record<
  'tr' | 'en',
  Record<'indoor' | 'outdoor' | 'vehicle', { label: string; steps: DisasterStep[]; donts: string[] }>
> = {
  tr: {
    indoor: {
      label: 'Ev / Bina İçi',
      steps: [
        { title: 'ÇÖK – KAPAN – TUTUN (Yaşam Üçgeni)', detail: 'Hemen dizlerinin üzerine çök; sağlam bir masa yanına/altına, çamaşır-bulaşık makinesi veya ağır koltuk yanına cenin pozisyonunda uzan. Ense ve başını ellerinle koru, sarsıntı bitene kadar o nesneye sıkıca tutun.', critical: true },
        { title: 'Mutfak & Banyo Tehlikeleri', detail: 'Ocak başındaysan sarsıntı anında uzanıp kapatabiliyorsan ocağı kapat; değilse derhal uzaklaş. Mutfak dolapları ve banyo aynaları düşüp kesici parçalar oluşturur; sırtını cama dön.' },
        { title: 'Gece Yataktayken Yakalanırsan', detail: 'Yataktan çıkıp karanlıkta koşma! Yastık ve yorganla başını/boynunu ört, yatağın sağlam bazasının hemen yanına yuvarlanıp cenin pozisyonu al. Başucunda daima terlik ve el feneri bulundur.' },
      ],
      donts: [
        'Balkona, pencereye çıkma ve ASLA atlama (yaralanmaların büyük bölümü buradan oluşur).',
        'Sarsıntı sürerken merdivenlere koşma (merdiven sahanlıkları en zayıf ve ilk kopan bölgelerdir).',
        'Asansöre binme; sarsıntı anında içindeysen tüm kat tuşlarına bas ve durduğu ilk katta in.',
        'Kapı eşiğinde durma (modern yapılarda kapı kasaları taşıyıcı değildir; kapı çarpıp el/kafa ezer).',
      ],
    },
    outdoor: {
      label: 'Açık Alan / Sokak',
      steps: [
        { title: 'Binalardan & Hatlardan Uzaklaş', detail: 'Bina cephelerinden, cam giydirmelerden, balkon çıkmalarından, sokak lambalarından, yüksek gerilim hatlarından ve reklam panolarından en az bina yüksekliği kadar uzağa, açık alana çömel.' },
        { title: 'Kıyı Şeridi / Tsunami Riski', detail: 'Kıyıdaysan ve uzun/şiddetli bir sarsıntı olduysa veya deniz aniden çekiliyorsa uyarı beklemeden derhal yüksek rakıma (+30 m veya 2 km iç kesim) yürü.' },
      ],
      donts: [
        'Binaların hemen dibindeki kaldırımlarda bekleme (parapet, sıva, klima dış ünitesi ve cam yağar).',
        'Tünel, alt geçit, köprü ve duvar kenarlarına sığınma.',
      ],
    },
    vehicle: {
      label: 'Araç İçinde',
      steps: [
        { title: 'Sağa Çek & Bekle', detail: 'Viyadük, köprü, elektrik direği ve yüksek binalardan uzak güvenli bir boşluğa çek, el frenini çekip motoru durdur. Kemer takılı şekilde araç içinde kal (araç tavanı çöken hafif enkazdan korur).' },
        { title: 'Köprü veya Tüneldeysen', detail: 'Araç ilerleyebiliyorsa derhal köprüyü/tüneli terk et. Yoldan çıkamıyorsan aracı durdurup araç yanındaki boşlukta çömelerek başını koru.' },
      ],
      donts: [
        'Enerji hatları aracın üzerine düştüyse ASLA metal kaportaya dokunup dışarı adım atma; kurtarma gelene kadar araç içinde kal.',
        'Deprem sonrası hasarlı köprü ve üst geçitlerden geçmeye devam etme.',
      ],
    },
  },
  en: {
    indoor: {
      label: 'Indoors / Building',
      steps: [
        { title: 'DROP – COVER – HOLD ON', detail: 'Drop immediately onto hands and knees next to a sturdy low table, washing machine, or heavy sofa in fetal position. Shield head and neck with your arms and hold on until shaking stops.', critical: true },
        { title: 'Kitchen & Glass Hazards', detail: 'If right next to a stove, turn it off quickly; otherwise step away from overhead cabinets, fridges, and windows immediately.' },
        { title: 'In Bed at Night', detail: 'Stay near bed, roll onto floor beside a sturdy bed base or cover head with a heavy pillow. Keep sturdy shoes and a flashlight within arm’s reach.' },
      ],
      donts: [
        'NEVER jump from balconies or windows.',
        'NEVER run onto staircases while shaking (stairwells fail first).',
        'NEVER use elevators; if inside, hit all floor buttons and exit at the first stop.',
        'Do NOT stand in doorways; modern frames are not load-bearing.',
      ],
    },
    outdoor: {
      label: 'Outdoors / Street',
      steps: [
        { title: 'Move Clear of Structures', detail: 'Get away from building facades, glass, power lines, streetlights, and billboards to an open space at least 1.5x building height away, then crouch low.' },
        { title: 'Coastal / Tsunami Zone', detail: 'If near sea and shaking is strong/long or sea recedes suddenly, move to high ground immediately without waiting for sirens.' },
      ],
      donts: [
        'Do not stand on sidewalks under balconies, AC units, or glass walls.',
        'Avoid underpasses, bridges, retaining walls, and coastal piers.',
      ],
    },
    vehicle: {
      label: 'Inside Vehicle',
      steps: [
        { title: 'Pull Over & Stay Inside', detail: 'Pull clear of overpasses, bridges, utility poles, and buildings. Set parking brake and keep seatbelt fastened inside the car until shaking ends.' },
      ],
      donts: [
        'If power lines fall onto the vehicle, stay inside and touch NO metal until utility shuts power off.',
        'Do not drive across cracked roads, bridges, or ramps afterward.',
      ],
    },
  },
};

export const RESCUE_STEPS = {
  tr: [
    {
      phase: '1. Sahne Güvenliği & Enerji Kesimi',
      badge: 'ZORUNLU',
      detail: 'Yıkılan binaya koşmadan önce: dış doğalgaz ana vanasını saat yönüne (boruya dik konuma) kapat, elektrik ana şalterini indir. Kıvılcım çıkaracak telefon flaşı/çakmak/matkap KULLANMA; yukarıdan sarkan kırık beton/cam riskini tara.',
      warn: 'Kendin enkaz altında kalırsan ikinci kurtarıcıya yük olursun; sallanan tavan/kolon varsa içeri girme!',
    },
    {
      phase: '2. Akustik Dinleme (Mutlak Sessizlik Protokolü)',
      badge: 'ALTIN KURAL',
      detail: 'Çevredeki herkesi susturup jeneratör ve araç motorlarını kapattır. Tam 2–3 dakika çıt çıkarmadan dinle. Metal veya beton su/kalorifer borularına ritmik 3 vuruş yap ("VUR-VUR-VUR"), bekle ve insan sesi/inilti dinle.',
      warn: 'Kalabalık gürültüsü zayıf nefes veya boru vuruşunu tamamen bastırır.',
    },
    {
      phase: '3. Kaldıraç, Kriko & Çapraz Takozlama (Cribbing)',
      badge: 'MEKANİK',
      detail: 'Kişiyi sıkıştıran ağır kiriş veya beton plakayı kaldırırken her 2–3 cm yükselmede altına mutlaka sağlam ahşap/beton takoz (cribbing) yerleştir. Böylece kriko kayarsa plaka tekrar yaralının üstüne düşmez.',
      warn: 'Yükü taşıyan tek kolonu/taş parçasını veya kirişi ASLA kontrolsüz çekip kesme; üst katları zincirleme çökertebilirsin!',
    },
    {
      phase: '4. EZİLME SENDROMU (Crush Syndrome) Hayat Kurtaran Uyarı',
      badge: 'KRİTİK TIBBİ',
      detail: 'Ağır yük altında 1 saatten uzun süre ezilmiş bir bacak/kol veya gövde aniden serbest bırakılırsa, ölü kas dokusundan kana hızla potasyum ve miyoglobin hücum ederek dakikalar içinde kalbi durdurabilir. Mümkünse çıkarmadan ÖNCE sağlık/UMKE ekibini bekle, kişiye bilinci açıksa su içir ve ekibe sıkışma süresini bildir.',
      warn: 'Uzuv ağır ezilmiş ve uzun süre baskı altında kaldıysa, sağlık ekibi sıvı/ilaç başlamadan kontrolsüzce bloku çekmek ani ölüme yol açabilir!',
    },
    {
      phase: '5. Çıkarma, Omurga Koruma & İlk Triage',
      badge: 'TAHLİYE',
      detail: 'Baş ve boynu iki elinle/battaniyeyle düz eksende sabitleyerek kaydır (bükme!). Toz solumuş kazazedeye önce ağzındaki tozu silip solunumu aç, KPR/turnike/sıcak tutma uygulayıp Tıbbi Triyaj sekmesine kaydet.',
    },
  ],
  en: [
    {
      phase: '1. Scene Safety & Utility Shutoff',
      badge: 'MANDATORY',
      detail: 'Shut off main gas valve (turn perpendicular to pipe) and main electrical breaker first. Keep open flames, lighters, and sparking tools away. Check overhead slabs for secondary collapse hazards before entering.',
      warn: 'Never enter an actively shifting void; an injured rescuer stops the rescue.',
    },
    {
      phase: '2. Absolute Silence & Acoustic Hailing',
      badge: 'GOLD RULE',
      detail: 'Silence bystanders and shut down engines/generators for 2–3 full minutes. Knock 3 distinct blows on pipes or structural walls, then listen silently for faint tapping or breathing.',
      warn: 'Crowd chatter or idling generators easily mask faint breathing or tapping sounds.',
    },
    {
      phase: '3. Jacking & Box Cribbing Stabilization',
      badge: 'MECHANICAL',
      detail: 'When lifting concrete slabs using levers or bottle jacks, insert wooden cribbing blocks every 2–3 cm as you lift ("lift an inch, crib an inch") so load failure never crushes the victim.',
      warn: 'NEVER pull key debris or cut columns supporting ceiling voids.',
    },
    {
      phase: '4. CRUSH SYNDROME Lifesaving Warning',
      badge: 'CRITICAL MED',
      detail: 'If a limb or torso has been pinned under heavy weight for 1+ hour, sudden release floods the bloodstream with potassium and toxins, causing rapid cardiac arrest. Wait for paramedics/IV fluids when possible, hydrate if alert, and report exact pin time.',
      warn: 'Sudden unassisted release after prolonged crush can cause fatal hyperkalemia within minutes!',
    },
    {
      phase: '5. Extraction, C-Spine Protection & Triage',
      badge: 'EVACUATION',
      detail: 'Keep head/neck aligned during extraction, clear dust from airway, protect from hypothermia with foil blanket, and log victim priority in the Triage console.',
    },
  ],
};

export const FIRE_CLASSES = [
  { code: 'A', nameTr: 'Katı Madde (Ahşap, Kumaş, Kağıt)', nameEn: 'Solids (Wood, Paper, Cloth)', bestTr: 'Su, KKT (ABC), Köpük', bestEn: 'Water, ABC Dry Powder, Foam', forbidTr: '—', forbidEn: '—' },
  { code: 'B', nameTr: 'Yanıcı Sıvı (Benzin, Tiner, Boya)', nameEn: 'Flammable Liquids (Fuel, Paint)', bestTr: 'Köpük, KKT (ABC/BC), CO₂', bestEn: 'Foam, Dry Powder, CO₂', forbidTr: 'ASLA Tazyikli Su Kullanma (yayar)', forbidEn: 'NEVER Jet Water (spreads fire)' },
  { code: 'C', nameTr: 'Yanıcı Gaz (LPG Tüp, Doğalgaz, Propan)', nameEn: 'Gases (LPG Cylinder, Natural Gas)', bestTr: 'Vana Kapatma + KKT + Gövde Soğutma', bestEn: 'Shut Valve + Dry Powder + Cool Shell', forbidTr: 'Gaz akarken yalnızca alevi söndürüp kaçma (patlayıcı birikim olur)', forbidEn: 'Do not blow out flame while gas still leaks' },
  { code: 'E / C*', nameTr: 'Enerjili Elektrik & Pano Yangını', nameEn: 'Energized Electrical / Panel', bestTr: 'CO₂ (Karbondioksit), Sigortayı Kes + KKT', bestEn: 'Cut Breaker + CO₂ / Dry Powder', forbidTr: 'ASLA Su veya Köpük Kullanma (elektrik çarpması!)', forbidEn: 'NEVER Water or Foam (electrocution!)' },
  { code: 'F / K', nameTr: 'Kızgın Yemek Yağı / Fritöz', nameEn: 'Cooking Oils & Grease', bestTr: 'Metal Kapak Kaydırma, Yangın Battaniyesi, Sıkılmış Islak Bez', bestEn: 'Slide Metal Lid, Fire Blanket', forbidTr: 'ASLA SU DÖKME (dev alev patlaması yapar!)', forbidEn: 'NEVER POUR WATER (explosive fireball!)' },
];

export const GO_BAG_ITEMS: GoBagItem[] = [
  { id: 'gb_water', cat: 'water', nameTr: 'İçme Suyu (PET / Kapalı Şişe)', nameEn: 'Drinking Water (Sealed Bottles)', unitTr: 'Litre', unitEn: 'Liters', perPersonPerDay: 3.5, weightKg: 1.0, whyTr: 'Kişi başı günde en az 3 L içme + temel yıkama gerekir. Susuzluk 72 saatte hayati risk yaratır.', whyEn: 'Minimum 3–4 L/person/day needed for hydration & emergency rinse.', priority: 'P1' },
  { id: 'gb_chlorine', cat: 'water', nameTr: 'Kokusuz %5 Çamaşır Suyu + Damlalık / Su Tableti', nameEn: 'Unscented Bleach 5% + Dropper / Purification Tabs', unitTr: 'Şişe', unitEn: 'Bottles', fixedQty: 1, weightKg: 0.25, whyTr: 'Şüpheli suları arıtmak için: berrak 1 L suya 2 damla, 30 dk bekle (Triyaj hesaplayıcıya bak).', whyEn: 'Disinfects unsafe water: 2 drops/L clear water, wait 30 min.', priority: 'P1' },
  { id: 'gb_filter', cat: 'water', nameTr: 'Taşınabilir Su Filtresi (Sawyer/Lifestraw)', nameEn: 'Portable Water Filter Straw / Microfilter', unitTr: 'Adet', unitEn: 'Units', fixedQty: 1, weightKg: 0.15, whyTr: 'Tortu, bakteri ve parazitleri elektrik olmadan anında süzer.', whyEn: 'Filters bacteria and sediment without power.', priority: 'P2' },
  { id: 'gb_food', cat: 'food', nameTr: 'Yüksek Kalorili Bozulmaz Gıda (Konserve, Hurma, Tahin, Enerji Bar)', nameEn: 'No-Cook Calorie Food (Canned, Dates, Energy Bars)', unitTr: 'Porsiyon', unitEn: 'Portions', perPersonPerDay: 3, weightKg: 0.35, whyTr: 'Pişirme gerektirmeyen, su tükettirmeyen yüksek enerjili kuru ve konserve gıda + konserve açacağı.', whyEn: 'Ready-to-eat high-energy rations + manual can opener.', priority: 'P1' },
  { id: 'gb_ors', cat: 'med', nameTr: 'İlk Yardım Seti, Turnike (CAT), Steril Gazlı Bez & WHO ORS', nameEn: 'First Aid Kit, Tourniquet, Gauze & Oral Rehydration Salts', unitTr: 'Set', unitEn: 'Kits', fixedQty: 1, weightKg: 0.8, whyTr: 'Ağır arteriyel kanamada turnike hayat kurtarır; ORS tuz-şeker paketi ishal şokunu önler.', whyEn: 'Controls arterial hemorrhage and prevents dehydration shock.', priority: 'P1' },
  { id: 'gb_chronic', cat: 'med', nameTr: 'Kişisel Reçeteli İlaçlar (Tansiyon, Şeker, Astım — En Az 7 Günlük)', nameEn: 'Personal Prescription Meds (7+ Day Supply)', unitTr: 'Paket', unitEn: 'Packs', fixedQty: 1, requiresMed: true, weightKg: 0.3, whyTr: 'Deprem sonrası eczaneler günlerce kapalı kalabilir; soğuk zincir gerekiyorsa izotermal çanta ekleyin.', whyEn: 'Pharmacies remain closed after disasters; include cooling pouch if insulin.', priority: 'P1' },
  { id: 'gb_baby', cat: 'med', nameTr: 'Bebek Maması, Bez, Pişik Kremi & Ateş Düşürücü Şurup', nameEn: 'Baby Formula, Diapers & Pediatric Meds', unitTr: 'Paket', unitEn: 'Packs', perPersonPerDay: 2, requiresBaby: true, weightKg: 0.6, whyTr: 'Bebeklerde sıvı kaybı yetişkinlerden 4 kat hızlı gelişir.', whyEn: 'Infants dehydrate far faster than adults; keep closed water dedicated.', priority: 'P1' },
  { id: 'gb_pet', cat: 'food', nameTr: 'Evcil Hayvan Kuru Maması, Tasma & Aşı Karnesi Kopyası', nameEn: 'Pet Dry Food, Leash & Vaccination Copy', unitTr: 'Günlük Paket', unitEn: 'Day Packs', fixedQty: 3, requiresPet: true, weightKg: 0.5, whyTr: 'Barınma alanlarında tasma zorunludur.', whyEn: 'Required in shelters & relocation centers.', priority: 'P2' },
  { id: 'gb_n95', cat: 'tools', nameTr: 'FFP2 / N95 Toz Maskesi (Enkaz Asbest & İnce Toz İçin)', nameEn: 'N95 / FFP2 Dust Respirator Masks', unitTr: 'Adet', unitEn: 'Pcs', perPersonFixed: 4, weightKg: 0.05, whyTr: 'Enkazdaki beton tozu, silika ve asbest akciğerleri kalıcı tıkar; bez maske yetmez.', whyEn: 'Concrete & asbestos collapse dust severely damages airways.', priority: 'P1' },
  { id: 'gb_whistle', cat: 'tools', nameTr: 'Yüksek Sesli Düdük + Kafa/El Feneri + Yedek Pil', nameEn: 'Emergency Whistle + Headlamp/Flashlight + Spare Batteries', unitTr: 'Set', unitEn: 'Sets', perPersonFixed: 1, weightKg: 0.25, whyTr: 'Enkazda bağırmaktan 10 kat az oksijen harcar ve çok daha uzağa ulaşır.', whyEn: 'Uses minimal oxygen compared to shouting under debris.', priority: 'P1' },
  { id: 'gb_blanket', cat: 'tools', nameTr: 'Termal Acil Battaniye (Folyo) & Yağmurluk', nameEn: 'Mylar Thermal Emergency Blanket & Poncho', unitTr: 'Adet', unitEn: 'Pcs', perPersonFixed: 1, weightKg: 0.12, whyTr: 'Vücut ısısının %85’ini geri yansıtarak hipotermi ve travma şokunu önler.', whyEn: 'Retains ~85% body heat against hypothermia and shock.', priority: 'P1' },
  { id: 'gb_glove', cat: 'tools', nameTr: 'Kesilmez İş Eldiveni, Çok Amaçlı Çakı, Güçlü Bant & Çakmak', nameEn: 'Work Gloves, Multitool, Duct Tape & Lighter', unitTr: 'Set', unitEn: 'Sets', fixedQty: 1, weightKg: 0.6, whyTr: 'Enkazdan cam/demir ayırırken el yaralanmalarını önler.', whyEn: 'Protects hands around broken glass, steel, and concrete.', priority: 'P2' },
  { id: 'gb_radio', cat: 'power', nameTr: 'Powerbank (20.000 mAh+) & Pilli/Dinamolu FM Radyo', nameEn: '20,000+ mAh Powerbank & Crank/Battery FM Radio', unitTr: 'Set', unitEn: 'Sets', fixedQty: 1, weightKg: 0.65, whyTr: 'Baz istasyonları çökünce tek resmi duyuru kanalı FM radyodur. Şarj kablolarını ekle.', whyEn: 'FM radio works when cellular networks collapse.', priority: 'P1' },
  { id: 'gb_docs', cat: 'docs', nameTr: 'Su Geçirmez Dosyada Kimlik/Tapu Fotokopisi, Nakit Para & Yedek Anahtar', nameEn: 'Waterproof Folder (IDs, Deeds), Cash & Spare Keys', unitTr: 'Dosya', unitEn: 'Folders', fixedQty: 1, weightKg: 0.2, whyTr: 'POS ve ATM’ler elektrik yokken çalışmaz; küçük banknotlar hayati önem taşır.', whyEn: 'ATMs and card terminals fail during power outages.', priority: 'P1' },
  { id: 'gb_usb', cat: 'docs', nameTr: 'Bu USB Çevrimdışı Portal (Harita + Kiwix + Şifreli Kasa)', nameEn: 'This USB Shelter Portal (Maps + Kiwix + Encrypted Vault)', unitTr: 'Disk', unitEn: 'Drive', fixedQty: 1, weightKg: 0.05, whyTr: 'Telefona OTG veya bilgisayara takarak internetsiz harita, tıp ve belgelere erişin.', whyEn: 'Connect to phone (OTG) or PC for offline maps, medicine, and IDs.', priority: 'P1' },
  { id: 'gb_hyg', cat: 'hygiene', nameTr: 'Islak Mendil, Ağır Hizmet Çöp Poşeti (Tuvalet/Enkaz), Sabun', nameEn: 'Wet Wipes, Heavy Trash Bags, Soap/Sanitizer', unitTr: 'Paket', unitEn: 'Packs', perPersonFixed: 1, weightKg: 0.35, whyTr: 'Şebeke suyu kesikken enfeksiyon ve dizanteriyi önler.', whyEn: 'Prevents infectious disease outbreaks during water shutoffs.', priority: 'P2' },
];

export const POST_TIMELINES = {
  tr: {
    quake: [
      { window: '0–1 SAAT (İlk Güvenlik)', items: ['Kendin ve ailen için yaralanma & aktif kanama kontrolü yap.', 'Gaz kokusu veya hasar varsa doğalgaz vanasını ve ana şalteri kapat (kibrit/sigorta açma).', 'Hasarlı binayı merdiven/asansör duvarlarına yaslanmadan derhal terk et; açık toplanma alanına geç.', 'Yalnızca SMS / mesajlaşma kullan (sesli aramalar şebekeyi kilitler).'] },
      { window: '1–6 SAAT (Barınma & Dinleme)', items: ['Artçı sarsıntılar için yapı diplerinden en az 1.5 bina boyu uzakta kal; hasarlı eve eşya için GİRME.', 'Enkaz yakınıysan kalabalığı organize et, gürültüyü kesip borulara vurarak dinleme başlat.', 'Yaralıları soğuktan ve şoktan korumak için altına karton/mat ve üstüne acil battaniye ser.'] },
      { window: '6–24 SAAT (Su & İlk İhtiyaç)', items: ['Şebeke suyunu içmeden önce mutlaka kaynat veya %5 klor hesaplayıcısıyla dezenfekte et.', 'Açık dışkı/çöp alanını çadır/toplanma bölgesinden en az 30 m uzağa (rüzgar altı ve su kaynağından aşağı eğime) izole et.', 'Acil çantadaki güç kaynağını koru (radyo açık, telefon uçak/tasarruf modunda).'] },
      { window: '24–72+ SAAT (Koordinasyon)', items: ['Çevre & Afet yetkilisi resmi inceleme (hasarsız raporu) vermeden hiçbir betonarme binaya geri yerleşme.', 'Bulaşıcı ishal, ateş veya yara enfeksiyonu belirtilerini günlük takip edip triyaj ekibine bildir.'] },
    ],
    fire: [
      { window: '0–30 DK (Tahliye & Gaz Kesimi)', items: ['Tüm kişileri sayarak güvenli çıkışa topla; eşya için ASLA geri dönme.', 'Dışarı çıkınca gaz vanasını ve mümkünse dış panodan enerjiyi kes, itfaiyeye (112) kat/gaz/kimyasal bilgisini ver.', 'Duman soluyan, kaşı/burnu islenen veya sesi kısılan kişiyi oksijen/hastane önceliğine al (hava yolu ödemi saatler sonra gelişebilir).'] },
      { window: '1–6 SAAT (Gizli Kor & Zehirlenme)', items: ['İtfaiye "tam söndürme" onayı vermeden içeri girme (duvar/tavan arası gizli korlar yeniden parlayabilir).', 'Baş ağrısı, baş dönmesi, bulantı varsa karbonmonoksit (CO) zehirlenmesi şüphesiyle acil temiz hava + tıbbi destek sağla.'] },
      { window: '24–72 SAAT (Yapı & Elektrik Denetimi)', items: ['Isıya maruz kalmış tesisat kabloları erimiş olabileceğinden uzman elektrikçi görmeden sigorta kaldırma.', 'Yangın dumanı ve söndürme kimyasalına maruz kalan açık gıda ve ilaçları imha et.'] },
    ],
    flood: [
      { window: '0–2 SAAT (Yüksek Zemin & Akım)', items: ['Su basan bodrum/zemin kattan derhal üst katlara veya yüksek tepeye çık.', 'Kopmuş elektrik direği veya suya temas etmiş priz varsa ASLA suya adım atma.', 'Karanlıkta rögar kapakları basınçtan açılmış olabilir; yürümek zorundaysan uzun bir sopa ile önünü yoklayarak ilerle.'] },
      { window: '2–24 SAAT (Kontaminasyon & Enerji)', items: ['Sel suları lağım, yakıt ve ağır metal taşır -> yaralanan deriyi derhal temiz su+sabunla yıka (tetanos/leptospiroz riski).', 'Sel çekildikten sonra evdeki tüm priz, kombi ve şalterleri tamamen kuruyup yetkili kontrol etmeden AÇMA.'] },
      { window: '24–72+ SAAT (Gıda & Küf Önlemi)', items: ['Sel suyuna temas etmiş karton kutu, kağıt ambalajlı, açık veya çevirmeli kapaklı tüm gıda ve ilaçları İMHA ET (yalnızca sağlam metal konserve dışını yıkayıp klorla sterilize ederek kullan).', 'Çamurlu zemini eldiven/çizme ile temizleyip havalandır; şebeke suyu bulanıksa çift doz klorla (1 L -> 4 damla) veya 3 dk kaynat.'] },
    ],
  },
  en: {
    quake: [
      { window: '0–1 HOUR (Immediate Safety)', items: ['Check yourself and family for injuries and arterial bleeding.', 'If you smell gas or see damage, shut off the main gas valve and breaker without touching switches or flames.', 'Evacuate damaged structures avoiding elevators and damaged stairwells; use SMS instead of voice calls.'] },
      { window: '1–6 HOURS (Aftershocks & Search)', items: ['Stay 1.5x building height away from cracked structures for aftershocks; NEVER re-enter for valuables.', 'Organize quiet acoustic listening if survivors may be trapped nearby.', 'Insulate victims off cold ground with cardboard/foil blankets to prevent hypothermia.'] },
      { window: '6–24 HOURS (Water & Sanitation)', items: ['Boil or chlorinate all unverified water before drinking.', 'Keep toilet/waste trenches at least 30 m downhill from water and camp.', 'Switch phones to low-power mode and monitor crank/battery FM radio.'] },
      { window: '24–72+ HOURS (Inspection)', items: ['Do NOT sleep indoors until structural engineers declare the building safe.', 'Monitor wounds, fever, and diarrhea cases carefully in the Triage tab.'] },
    ],
    fire: [
      { window: '0–30 MIN (Muster & Airway)', items: ['Account for every occupant outside at safe assembly point; never re-enter.', 'Shut off exterior gas valve if accessible and give firefighters floor/chemical details.', 'Prioritize anyone with singed eyebrows/nostrils, soot in sputum, or hoarseness for airway burn evaluation.'] },
      { window: '1–6 HOURS (Re-ignition & CO)', items: ['Wait for fire crew overhaul clearance (smoldering embers inside walls can reignite).', 'Check anyone with headache/nausea for carbon monoxide exposure.'] },
      { window: '24–72 HOURS (Utilities & Food)', items: ['Do NOT energize wet or heat-damaged electrical panels until inspected.', 'Discard all non-hermetic food and medication exposed to smoke or extinguisher chemicals.'] },
    ],
    flood: [
      { window: '0–2 HOURS (High Ground & Current)', items: ['Move above flood level immediately; NEVER walk or drive across moving floodwater.', 'Stay clear of downed power lines, flooded substations, and submerged manholes (probe ground with a stick if forced to wade).'] },
      { window: '2–24 HOURS (Sewage & Electricity)', items: ['Treat all floodwater as sewage/chemical hazard; scrub wounds with clean water & soap immediately.', 'Keep main power & gas off until all wiring/appliances are inspected dry.'] },
      { window: '24–72+ HOURS (Food & Mold)', items: ['Discard any food/meds in paper, cardboard, or screw-cap jars touched by floodwater.', 'Boil or double-chlorinate turbid tap/well water and scrub mud/mold with gloves & boots.'] },
    ],
  },
};

export interface SurvivalTacticCard {
  id: string;
  cat: 'forest' | 'water_solar' | 'cold_heat' | 'signal_urban';
  badgeTr: string;
  badgeEn: string;
  titleTr: string;
  titleEn: string;
  summaryTr: string;
  summaryEn: string;
  stepsTr: string[];
  stepsEn: string[];
  aiPromptTr: string;
  aiPromptEn: string;
}

export const FIELD_TACTICS: SurvivalTacticCard[] = [
  {
    id: 'forest_slls',
    cat: 'forest',
    badgeTr: 'ORMAN & GÖRÜŞ',
    badgeEn: 'FOREST & RECON',
    titleTr: 'Sık Orman & Çalılıkta SLLS Taktiği, Görüş ve Hareket',
    titleEn: 'SLLS Tactic, Line-of-Sight & Movement in Dense Woods',
    summaryTr: 'Görüş mesafesinin 10–30 metreye düştüğü sık ağaçlık ve çalılık arazide hem tehlikeden korunmak hem kaybolmadan ilerlemek için temel keşif kuralıdır.',
    summaryEn: 'Core field discipline for thick brush and timber where line of sight drops to meters.',
    stepsTr: [
      'SLLS Protokolü (Her 50–100 metrede bir): DUR (Stop) → BAK (Look — dal kırığı, ayak izi, yüksek nokta, gevşek kaya) → DİNLE (Listen — motor, akarsu, köpek, taş düşmesi) → KOKLA (Smell — duman, mazot, leş, kimyasal).',
      'Tam tepe sırtının üstünden yürüme (siluet verirsin): Sırtın 10–20 m aşağı yan eğiminden ("askerî tepe/yan sırt" hattı) ilerle.',
      'Dere ve kuru kanyon tabanları enkaz/heyelan/ani sel tuzağıdır; açık dere yatağını takip edeceksen bir kenar yamacın yüksek sekisinden yürü.',
      'Karanlık veya siste yön tayini: Saatin akrebini güneşe tut; akrep ile 12’nin tam ortası Güneyi gösterir. Gece Küçük Ayı ucundaki Kutup Yıldızı (Polaris) Kuzeyi verir.',
    ],
    stepsEn: [
      'Execute SLLS every 50–100 m: Stop, Look (broken brush, slides, trails), Listen (vehicles, water, rockfall), Smell (smoke, fuel).',
      'Stay 10–20 m below ridgelines instead of walking the crest silhouette.',
      'Avoid walking inside narrow dry canyon beds due to flash-flood and rockfall hazards; travel the mid-slope bank.',
      'Day navigation: Point analog hour hand at Sun; halfway to 12 marks South (Northern Hemisphere). Night: Polaris.',
    ],
    aiPromptTr: 'Sık ağaçlı, çalılı ve dik arazide ilerlerken SLLS keşif tekniği, kaybolmama, tuzak/heyelan tespiti ve vahşi hayvan güvenliği adımlarını anlat.',
    aiPromptEn: 'Explain dense forest SLLS reconnaissance, terrain hazard detection, and wildlife safety tactics.',
  },
  {
    id: 'forest_shelter_water',
    cat: 'forest',
    badgeTr: 'BARINAK & YALITIM',
    badgeEn: 'SHELTER & INSULATION',
    titleTr: 'Arazide Hızlı Yağmur/Rüzgar Barınağı ve Zemin Yalıtımı',
    titleEn: 'Field Rain/Wind Shelter & Ground Heat Insulation',
    summaryTr: 'İnsan vücudu soğuk toprağa havadan 20 kat daha hızlı ısı kaybeder; üstten çatı yapmadan önce mutlaka alt zemin yalıtımı hazırlanmalıdır.',
    summaryEn: 'Conductive heat loss to cold wet ground is far faster than air loss; insulate underneath first.',
    stepsTr: [
      'Konum seçimi: Kuru dere yatağına, devrik/ölü dallı ("dul bırakan") ağaç altına ve çukur soğuk hava cebine ASLA kamp kurma.',
      'En az 15–20 cm kalınlığında kuru yaprak, çam iğnesi, karton veya çalı yatağı (sıkışınca 5 cm kalır) üzerine yat.',
      'Tek eğimli sundurma (Lean-To) veya A-çatı sırığı kur; rüzgarı arkaya al, çatıyı aşağıdan yukarı kiremit gibi yaprak/branda ile ört.',
      'Sabah çiği toplama: Gün doğmadan uzun otlara temiz tişört/bez sarıp yürü ve temiz kaba sık (günde 1–2 L temiz nem sağlar).',
    ],
    stepsEn: [
      'Never camp inside dry creek beds or beneath dead overhead tree limbs.',
      'Build at least 15–20 cm compressed leaf/pine-needle bed before pitching overhead cover.',
      'Pitch a windward lean-to or A-frame shingled bottom-up against windward slope.',
      'Harvest morning dew by tying clean cloth around ankles walking tall grass before sunrise.',
    ],
    aiPromptTr: 'Açık arazide ekipmansız yağmur ve soğuğa karşı sığınak kurma, zemin yalıtımı ve sabah çiyi ile su elde etme yöntemlerini detaylandır.',
    aiPromptEn: 'Explain improvised field shelter construction, ground insulation, and dew harvesting.',
  },
  {
    id: 'water_solar_still',
    cat: 'water_solar',
    badgeTr: 'SU & GÜNEŞ',
    badgeEn: 'WATER & SOLAR',
    titleTr: 'Güneş İmbik Çukuru (Solar Still) & Doğal Katmanlı Filtrasyon',
    titleEn: 'Solar Still Water Trap & Multi-Layer Sand Filtration',
    summaryTr: 'Akarsu bulunmayan veya suyun çamurlu olduğu bölgede plastik branda ve taşla damıtılmış su elde etme tekniğidir.',
    summaryEn: 'Distills clean moisture from damp soil or brackish water using sunlight and a plastic sheet.',
    stepsTr: [
      'Güneş alan nemli toprakta ~60 cm derinliğinde, 80 cm çapında çukur kaz; tam ortasına temiz toplama kabını yerleştir.',
      'Çevresine yeşil zehirsiz yaprak/ot koy (tohumla doğrudan suya değmesin), üzerine şeffaf plastik/branda serip kenarlarını toprakla kapat.',
      'Naylonun tam ortasına küçük bir taş koyarak kabın üstüne doğru koni eğimi ver -> buhar yoğuşup damla damla kaba akar.',
      'Doğal Ön Filtre: Kesilmiş PET şişeye alttan üste Bez → Odun Kömürü (ezilmiş) → İnce Kum → Çakıl doldur. Süzdükten sonra yine MUTLAKA kaynat veya klorla!',
    ],
    stepsEn: [
      'Dig 60 cm pit in sunlit damp earth; place clean cup in center and green vegetation around sides.',
      'Cover pit tightly with plastic sheet sealed at edges with soil, placing a small stone above the cup to form a drip cone.',
      'Improvised bottle pre-filter bottom-up: Cloth → Crushed Charcoal → Fine Sand → Gravel. ALWAYS boil or chlorinate afterward!',
    ],
    aiPromptTr: 'Doğada plastik şişe ile kömür-kum su filtresi yapımı ve Solar Still (güneş damıtma çukuru) kurulumunu adım adım açıkla.',
    aiPromptEn: 'Explain how to build a charcoal-sand water pre-filter and solar still in the field.',
  },
  {
    id: 'signal_ground_air',
    cat: 'signal_urban',
    badgeTr: 'SİNYAL & TELSİZ',
    badgeEn: 'SIGNALS & COMMS',
    titleTr: 'Uluslararası Kara-Hava Yardım İşaretleri & Pil Tasarrufu',
    titleEn: 'International Ground-Air Distress Signals & Comms Protocol',
    summaryTr: 'Telefon şebekesinin çöktüğü ortamda helikopter, İHA ve arama kurtarma ekiplerine görünür işaret bırakma ve telsiz nöbeti.',
    summaryEn: 'High-contrast ground-air markers and disciplined battery/radio check-in windows.',
    stepsTr: [
      '3’lü Evrensel Acil Kural: 3 düdük sesi, 3 parlak ışık çakması veya 3 ateş üçgeni acil yardım çağrısıdır ("Ben buradayım, tehlikedeyim").',
      'Açık zemine taş, dal veya parlak kumaşla en az 3 metre boyunda dev kodlar yaz:  V = Yardım Gerekiyor  •  X = Tıbbi Yardım Şart  •  → = Bu Yöne İlerliyoruz.',
      'Ayna / Parlak Metal Yansıtma: İki parmağını "V" yapıp ufuktaki helikopter/uçağı parmakların arasına al ve güneş ışığını V arasına yansıt.',
      'Telsiz & Telefon Saat Kuralı: Batarya bitmemesi için her saatin yalnızca ilk 5 dakikasında (xx:00–xx:05) cihaz açılıp dinleme/anons yapılır ("3×24 Nöbet").',
    ],
    stepsEn: [
      'Universal Rule of Three: 3 whistle blasts, 3 light flashes, or 3 fires mean distress.',
      'Mark open terrain at least 3 m tall: V = Require Assistance, X = Require Medical Assistance, Arrow = Proceeding this direction.',
      'Signal Mirror Aim: Frame target aircraft between two fingers in a V and flash sunlight through the gap.',
      'Radio/Phone Battery Rule: Power radios on only during top 5 minutes of each hour for scheduled check-ins.',
    ],
    aiPromptTr: 'Kayıp veya afet durumunda uluslararası kara-hava arama kurtarma işaretleri (V, X, ayna sinyali) ve PMR telsiz disiplinini açıkla.',
    aiPromptEn: 'Explain ground-to-air emergency signals, mirror flashing, and radio schedule discipline.',
  },
];
