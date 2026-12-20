#!/usr/bin/env python3
"""
SIĞINAK PORTAL — Offline Flora & Fungi SQLite FTS5 + Deadly Lookalike Builder & Query Engine (PH3-T04).
Zero third-party dependencies (100% Python stdlib: sqlite3 + json + csv + zipfile).
Compiles and queries `04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db` completely offline.
"""
import argparse
import csv
import io
import json
import os
import re
import sqlite3
import sys
import time
import urllib.request
import zipfile
from pathlib import Path

for _io in (sys.stdin, sys.stdout, sys.stderr):
    try:
        if hasattr(_io, "reconfigure"):
            _io.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

SCRIPT_DIR = Path(__file__).resolve().parent
DEFAULT_DB_PATH = SCRIPT_DIR / "flora_fungi.db"

MANDATORY_FUNGI_WARNING_TR = (
    "ÖLÜMCÜL TOKSİKOLOJİ KİLİDİ: Hiçbir yapay zeka veya görsel tanıyıcı bir mantarın yenilebilir olduğunu GARANTİ EDEMEZ! "
    "Mantarlarda 'Evrensel Yenilebilirlik Testi' (gümüş kaşık, soğanla kararma, hayvanların yemesi vb.) İŞE YARAMAZ ve ÖLÜMCÜLDÜR. "
    "Tek bir yanlış tanımlanan Amanita/Galerina mantarı geri dönüşü olmayan karaciğer/böbrek yetmezliği ve ölüme yol açar."
)
MANDATORY_FUNGI_WARNING_EN = (
    "FATAL TOXICOLOGY LOCK: NO AI or image classifier can guarantee a wild mushroom is safe to eat! "
    "Folk tests (silver spoon, peeling cap, animal bites) are FALSE and LETHAL. A single misidentified Amanita or Galerina causes irreversible organ failure and death."
)
MANDATORY_PLANT_WARNING_TR = (
    "BOTANİK GÜVENLİK UYARISI: Yabani bitkiler ölümcül zehirli ikizlerle (Baldıran, Acı Çiğdem, Güzelavrat Otu, Zakkum) karıştırılabilir. "
    "Pişirme gerektiren, ham zehirli veya gebelikte kontrendike türleri tüketmeyin."
)
MANDATORY_PLANT_WARNING_EN = (
    "BOTANICAL SAFETY WARNING: Wild plants frequently resemble deadly toxic lookalikes (Poison Hemlock, Autumn Crocus, Belladonna, Oleander). "
    "Verify diagnostic stems, odor, sap, and pregnancy/pediatric contraindications; never consume based solely on photo similarity."
)

TR_FOLD_MAP = str.maketrans({
    "ı": "i", "İ": "i", "I": "i",
    "ğ": "g", "Ğ": "g",
    "ü": "u", "Ü": "u",
    "ş": "s", "Ş": "s",
    "ö": "o", "Ö": "o",
    "ç": "c", "Ç": "c",
})


def fold_tr(text: str) -> str:
    if not text:
        return ""
    s = text.translate(TR_FOLD_MAP).lower()
    return re.sub(r"[^a-z0-9]+", " ", s).strip()


# Curated Türkiye & European Flora/Fungi Safety Atlas + Deadly Lookalike Cross-Links
CURATED_SPECIES = [
    # ==================== DEADLY MUSHROOMS (FUNGI) ====================
    {
        "kingdom": "Fungi",
        "scientific_name": "Amanita phalloides",
        "common_name_tr": "Köygöçüren / Evcikkıran / Ölüm Meleği",
        "common_name_en": "Death Cap",
        "family": "Amanitaceae",
        "genus": "Amanita",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "spore_print": "white",
        "gill_type": "free_gills",
        "ring_volva": "ring+volva",
        "odor": "sweet_honey_then_foul",
        "habitat": "Deciduous / oak / beech / chestnut forests (Türkiye & Europe)",
        "substrate": "soil_mycorrhizal",
        "symptoms_toxin": "AMATOXIN (Amatoksin & Fallotoksin): 6-24 saat gizli bekleme sonrası şiddetli kusma/ishal, ardından sahte iyileşme evresi ve ölümcül fulminan karaciğer + böbrek nekrozu!",
        "lookalikes": ["Agaricus campestris", "Amanita caesarea", "Russula virescens", "Tricholoma portentosum"],
        "key_diff_tr": "Sap dibinde torba biçimli ÇANAK (volva), sapta yakalık yüzük (annulus) ve sapla birleşmeyen SAF BEYAZ SERBEST LAMELLER bulunur. Yenebilir çayır mantarlarında (Agaricus) lameller pembe/çikolata kahverengidir ve volva yoktur.",
        "key_diff_en": "Sac-like basal volva cup at base of stem + skirt-like ring + pure WHITE free gills. Safe field mushrooms (Agaricus) have pink-to-chocolate gills and NO volva.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ (TEKNİK OLARAK EN ÖLÜMCÜL MANTAR): Yarım şapkası bile erişkin bir insanı öldürebilir. Pişirmek, kurutmak veya sirkeye basmak toksini YOK ETMEZ.",
        "warnings_en": "LETHAL (amatoxins): Cooking, drying, or freezing does NOT destroy amatoxins. Immediate emergency hospitalization required on suspicion.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Amanita virosa",
        "common_name_tr": "Beyaz Köygöçüren / Mahveden Melek",
        "common_name_en": "Destroying Angel",
        "family": "Amanitaceae",
        "genus": "Amanita",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "spore_print": "white",
        "gill_type": "free_gills",
        "ring_volva": "ring+volva",
        "odor": "radish_or_foul",
        "habitat": "Conifer and mixed woodland",
        "substrate": "soil_mycorrhizal",
        "symptoms_toxin": "AMATOXIN: Gecikmeli şiddetli gastroenterit, ağır hepatorenal yetmezlik.",
        "lookalikes": ["Agaricus campestris", "Agaricus arvensis", "Leucoagaricus leucothites"],
        "key_diff_tr": "Tamamen KAR BEYAZI şapka ve lameller + kök dibinde mutlaka çanak (volva). Beyaz lamelli + torbalı beyaz mantarlardan KESİNLİKLE uzak durun!",
        "key_diff_en": "Pure white cap, white free gills, white spore print, basal volva. Never confuse with Agaricus (pink/brown gills, no volva).",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: Ölüm Meleği türü; çayır ve kültür mantarı toplayanların en ölümcül tuzağıdır.",
        "warnings_en": "DEADLY TOXIC: Often mistaken for white button/meadow mushrooms.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Galerina marginata",
        "common_name_tr": "Cenaze Çanı / Kenarlı Galerina",
        "common_name_en": "Funeral Bell / Deadly Galerina",
        "family": "Hymenogastraceae",
        "genus": "Galerina",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "spore_print": "rust_brown",
        "gill_type": "adnate",
        "ring_volva": "ring_only",
        "odor": "mealy_flour",
        "habitat": "Rotting conifer and deciduous dead wood",
        "substrate": "dead_wood",
        "symptoms_toxin": "AMATOXIN: Amanita phalloides ile aynı ölümcül amatoksinleri içerir; akut karaciğer iflası!",
        "lookalikes": ["Armillaria mellea", "Kuehneromyces mutabilis", "Flammulina velutipes"],
        "key_diff_tr": "Odun üzerinde yetişen küçük kahverengi mantar; PAS KAHVERENGİ spor izi ve zarımsı ince halka taşır.",
        "key_diff_en": "Small brown wood-rotting cap with rusty-brown spore print and fragile stem ring.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: Ölü ağaç kütüklerinden küçük kahverengi mantar toplamak amatör toplayıcılar için aşırı risklidir.",
        "warnings_en": "DEADLY TOXIC (amatoxin): Do not harvest small brown wood-dwelling mushrooms.",
        "source": "DanishFungi / TR Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Cortinarius rubellus",
        "common_name_tr": "Ölümcül Örümcek Mantarı",
        "common_name_en": "Deadly Webcap",
        "family": "Cortinariaceae",
        "genus": "Cortinarius",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "spore_print": "rust_brown",
        "gill_type": "adnate",
        "ring_volva": "cobweb_cortina",
        "odor": "radish",
        "habitat": "Coniferous / mossy forests",
        "substrate": "soil_moss",
        "symptoms_toxin": "ORELLANINE: Yendikten 3 ila 14 GÜN SONRA belirti verir! Geri dönüşümsüz böbrek iflası ve diyaliz/nakil gereksinimi.",
        "lookalikes": ["Cantharellus cibarius"],
        "key_diff_tr": "Gerçek lamelli (bıçaklı) yapıya ve gençken sap çevresinde ÖRÜMCEK AĞI (cortina) liflerine ve PAS KAHVE spor izine sahiptir. Sarı kız (Cantharellus) mantarında ince kırılgan lamel yerine kalın körelmiş sahte kıvrımlar bulunur.",
        "key_diff_en": "True gills, cobweb-like cortina veil remnants, rusty spores, delayed 3-14 day nephrotoxicity.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ (GECİKMELİ BÖBREK İFLASI): Zehirlenme belirtileri 1-2 hafta sonra çıktığı için mantarla ilişkilendirilmesi geç kalabilir.",
        "warnings_en": "DEADLY NEPHROTOXIC (Orellanine): Kidney failure appears 3-14 days after ingestion.",
        "source": "DanishFungi / TR Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Gyromitra esculenta",
        "common_name_tr": "Sahte Kuzugöbeği / Beyin Mantarı",
        "common_name_en": "False Morel",
        "family": "Discinaceae",
        "genus": "Gyromitra",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "spore_print": "cream_white",
        "gill_type": "wrinkled_brain_cap",
        "ring_volva": "none",
        "odor": "pleasant_fruity",
        "habitat": "Sandy pine forests in spring",
        "substrate": "soil",
        "symptoms_toxin": "GYROMITRIN (MMH - Roket yakıtı hidrazin türevi): Kusma, ağır hemoliz, karaciğer nekrozu, nöbet ve koma! Haşlama buharı bile toksiktir.",
        "lookalikes": ["Morchella esculenta"],
        "key_diff_tr": "Enine kesildiğinde içi PAMUKSU / ODACIKLI DOLUDUR ve şapkası beyin kıvrımı gibi düzensiz loblar halindedir. Hakiki kuzugöbeği (Morchella) dikey kesildiğinde TEK PARÇA TAMAMEN BOŞTUR (içi boş bal peteği)!",
        "key_diff_en": "When sliced vertically: SOLID chambered interior + brain-like lobes. True morel (Morchella) is completely HOLLOW from cap tip to stem base.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: 'Haşlayınca yenir' efsanesi yüzünden her bahar can kayıplarına yol açar; kaynatma buharını solumak dahi zehirler.",
        "warnings_en": "DEADLY TOXIC (Gyromitrin/MMH): Fumes and ingestion can both be fatal.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Omphalotus olearius",
        "common_name_tr": "Ağulu Mantar / Zeytin Mantarı",
        "common_name_en": "Jack-o'-lantern Mushroom",
        "family": "Omphalotaceae",
        "genus": "Omphalotus",
        "edibility": "toxic",
        "toxicity_level": 2,
        "spore_print": "white_cream",
        "gill_type": "decurrent",
        "ring_volva": "none",
        "odor": "sweet_medicinal",
        "habitat": "Olive, oak and chestnut stumps (Aegean/Marmara/Mediterranean Türkiye)",
        "substrate": "wood_stumps",
        "symptoms_toxin": "ILLUDIN-S: Şiddetli kramp, saatlerce süren durdurulamayan kusma/ishal, karaciğer enzim yükselmesi.",
        "lookalikes": ["Cantharellus cibarius"],
        "key_diff_tr": "DOĞRUDAN AĞAÇ KÜTÜĞÜNDEN (özellikle zeytin/meşe) DEMET HALİNDE çıkar; ince keskin GERÇEK LAMELLİDİR. Sarı kız (Cantharellus) toprakta tek tek büyür, etli sahte damar sırtlıdır ve içi beyaz liflidir.",
        "key_diff_en": "Grows in dense clusters on tree stumps/buried roots with sharp true gills; Chanterelle grows on soil with blunt forked false ridges.",
        "warnings_tr": "ZEHİRLİ (TÜRKİYE'DE EN SIK SARIKIZLA KARIŞAN TÜR): Karanlıkta yeşilimsi biyolüminesans verebilir. Kesinlikle tüketmeyin.",
        "warnings_en": "TOXIC: Frequently confused with Chanterelles in Türkiye & Southern Europe.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Amanita muscaria",
        "common_name_tr": "Sinek Mantarı / Kırmızı Gelincik Mantarı",
        "common_name_en": "Fly Agaric",
        "family": "Amanitaceae",
        "genus": "Amanita",
        "edibility": "toxic",
        "toxicity_level": 2,
        "spore_print": "white",
        "gill_type": "free_gills",
        "ring_volva": "ring+volva_warty_bulb",
        "odor": "mild_earthy",
        "habitat": "Birch & pine woods",
        "substrate": "soil_mycorrhizal",
        "symptoms_toxin": "IBOTENIC ACID & MUSCIMOL: Deliryum, halüsinasyon, ataksi, nöbet ve koma (yağmur beyaz beneklerini yıkadığında kırmızı/turuncu yenebilir türlerle karışabilir!).",
        "lookalikes": ["Amanita caesarea"],
        "key_diff_tr": "Lamelleri ve sapı SAF BEYAZDIR. Yağmur üstündeki beyaz siğilleri yıkarsa turuncu-kırmızıya döner ve Sezar/İmparator mantarı (A. caesarea, ALTIN SARISI lamel ve saplı) sanılabilir.",
        "key_diff_en": "White gills and white stem (vs Amanita caesarea with bright golden-yellow gills and stem); rain washes off cap warts.",
        "warnings_tr": "ZEHİRLİ: Şiddetli nörotoksik/deliryum tablosu yapar.",
        "warnings_en": "TOXIC: Neurotoxic (muscimol/ibotenic acid).",
        "source": "DanishFungi / TR Toxicology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Rubroboletus satanas",
        "common_name_tr": "Şeytan Mantarı",
        "common_name_en": "Satan's Bolete",
        "family": "Boletaceae",
        "genus": "Rubroboletus",
        "edibility": "toxic",
        "toxicity_level": 2,
        "spore_print": "olive_brown",
        "gill_type": "pores",
        "ring_volva": "none",
        "latex_bruising": "turns_blue_when_cut",
        "odor": "foul_carrion",
        "habitat": "Calcareous oak/beech woods",
        "substrate": "soil_mycorrhizal",
        "symptoms_toxin": "BOLESATIN & MUSCARINE: Şiddetli kanlı kusma ve toksik gastroenterit.",
        "lookalikes": ["Boletus edulis"],
        "key_diff_tr": "Şapka altı GÖZENEKLERİ KIRMIZI-KAN RENGİDİR ve kesilince/ezilince hızla MAVİ-MORARIR; tebeşirimsi soluk şapka ve leş kokusu taşır.",
        "key_diff_en": "Crimson-red pore surface under cap + blue bruising when cut + foul odor (Porcini Boletus edulis has white/olive pores and never turns blue).",
        "warnings_tr": "ZEHİRLİ: Ayı/Porçini mantarı sanılarak toplanır. Kırmızı gözenekli veya kesilince hızla maviye dönen boletlerden kaçının.",
        "warnings_en": "TOXIC bolete with red pores and blue staining.",
        "source": "TR/EU Toxicology Core",
    },
    # ==================== CONDITIONAL / REFERENCE MUSHROOMS WITH LOOKALIKE LOCKS ====================
    {
        "kingdom": "Fungi",
        "scientific_name": "Cantharellus cibarius",
        "common_name_tr": "Sarı Kız / Kazayağı / Tavuk Mantarı",
        "common_name_en": "Golden Chanterelle",
        "family": "Cantharellaceae",
        "genus": "Cantharellus",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "spore_print": "pale_yellow",
        "gill_type": "false_forked_ridges",
        "ring_volva": "none",
        "odor": "apricot_fruity",
        "habitat": "Mossy oak/beech/pine soil (never on dead stumps)",
        "substrate": "soil",
        "symptoms_toxin": "Kendisi pişirilerek tüketilen bilimsel türdür ANCAK ölümcül/zehirli Omphalotus olearius (kütük mantarı) ve Cortinarius rubellus ile ölümcül benzerlik taşır.",
        "lookalikes": ["Omphalotus olearius", "Cortinarius rubellus"],
        "key_diff_tr": "Kesinlikle ÖLÜMCÜL İKİZ KONTROLÜ YAPIN: Kayısı kokulu olmalı, kütükte değil toprakta büyümeli, keskin gerçek lamel değil KÜT ÇATALLANMIŞ SAHTE KIVRIMLI olmalı, iç eti tam BEYAZ kalmalı.",
        "key_diff_en": "Must confirm blunt forked false ridges (not sharp gills), soil growth (not wood stumps), white flesh, apricot scent, AND rule out Omphalotus olearius & Cortinarius rubellus.",
        "warnings_tr": "DİKKAT — PİŞİRİLEREK TÜKETİLİR & ÖLÜMCÜL İKİZİ VAR: Yalnızca fiziksel doğrulama ve ikiz mantar (Ağulu Mantar / Örümcek Mantarı) dışlaması sonrası uzman gözetimi şarttır.",
        "warnings_en": "Requires cooking & strict deadly-lookalike exclusion (Omphalotus olearius & Cortinarius rubellus).",
        "source": "DanishFungi / TR Ethnobotany Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Morchella esculenta",
        "common_name_tr": "Hakiki Kuzugöbeği Mantarı",
        "common_name_en": "Common Morel",
        "family": "Morchellaceae",
        "genus": "Morchella",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "spore_print": "cream",
        "gill_type": "honeycomb_pits",
        "ring_volva": "none",
        "odor": "mild_earthy",
        "habitat": "Spring forest edges, orchards, post-fire clearings",
        "substrate": "soil",
        "symptoms_toxin": "ÇİĞ HALDE ZEHİRLİDİR (hemolizin içerir — mutlaka en az 15 dk iyice pişirilmelidir!). Ölümcül ikizi Gyromitra esculenta (Sahte Kuzugöbeği) ile karıştırılır.",
        "lookalikes": ["Gyromitra esculenta"],
        "key_diff_tr": "ALTIN KURAL: Boylamasına ikiye kesildiğinde şapka tepesinden sap tabanına kadar İÇİ KESİNTİSİZ TAMAMEN BOŞTUR! İçi doluysa/odacıklıysa ÖLÜMCÜL Sahte Kuzugöbeği (Gyromitra) olabilir.",
        "key_diff_en": "GOLDEN RULE: Slice vertically top-to-bottom — TRUE morel is 100% HOLLOW inside. Always cook thoroughly; RAW morels are toxic.",
        "warnings_tr": "HAM ZEHİRLİDİR (EN AZ 15 DK PİŞİRME GEREKTİRİR) & SAHTE KUZUGÖBEĞİ RİSKİ: Boyuna kesit içi tamamen boş değilse derhal atın.",
        "warnings_en": "TOXIC WHEN RAW (must cook thoroughly) + fatal lookalike Gyromitra esculenta.",
        "source": "TR/EU Mycology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Agaricus campestris",
        "common_name_tr": "Çayır Mantarı / İçi Kızıl Mantar",
        "common_name_en": "Meadow / Field Mushroom",
        "family": "Agaricaceae",
        "genus": "Agaricus",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "spore_print": "chocolate_brown",
        "gill_type": "free_gills",
        "ring_volva": "ring_only",
        "odor": "pleasant_mushroom",
        "habitat": "Open grassy meadows / pastures",
        "substrate": "soil_grassland",
        "symptoms_toxin": "Genç beyaz tomurcuk halinde ölümcül Amanita phalloides & Amanita virosa ile ölümcül benzerlik!",
        "lookalikes": ["Amanita phalloides", "Amanita virosa"],
        "key_diff_tr": "Çayır mantarının lamelleri ASLA beyaz kalmaz (gençken PEMBE, olgunlaşınca ÇİKOLATA KAHVERENGİDİR) ve sap tabanında ÇANAK/VOLVA YOKTUR.",
        "key_diff_en": "Gills turn pink then chocolate-brown, dark brown spore print, NO basal volva cup (unlike deadly Amanita virosa/phalloides).",
        "warnings_tr": "KRİTİK İKİZ KİLİDİ: Lamelleri hâlâ beyaz olan veya sapı tabanda çanak taşıyan mantarları KESİNLİKLE Amanita şüphesiyle reddedin.",
        "warnings_en": "Never eat button-stage white mushrooms before confirming pink/brown gills and absence of volva.",
        "source": "DanishFungi / TR Mycology Core",
    },
    {
        "kingdom": "Fungi",
        "scientific_name": "Boletus edulis",
        "common_name_tr": "Ayı Mantarı / Porçini",
        "common_name_en": "Porcini / Penny Bun",
        "family": "Boletaceae",
        "genus": "Boletus",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "spore_print": "olive_brown",
        "gill_type": "pores",
        "ring_volva": "none",
        "odor": "nutty_pleasant",
        "habitat": "Oak, chestnut, spruce forests",
        "substrate": "soil_mycorrhizal",
        "symptoms_toxin": "Zehirli Rubroboletus satanas (Şeytan mantarı) kırmızı gözenekleri ve kesilince hızla maviye dönen etiyle ayırt edilir.",
        "lookalikes": ["Rubroboletus satanas"],
        "key_diff_tr": "Şapka altı lamel değil süngerimsi gözenektir (gençken beyaz, sonra sarı-zeytin yeşili); kesildiğinde beyaz et MAVİYE DÖNMEZ ve gözenekler asla kırmızı değildir.",
        "key_diff_en": "White-to-olive pores (never red), white flesh does not stain blue when cut, netted upper stem.",
        "warnings_tr": "GÖZENEK VE RENK DEĞİŞİMİ KONTROLÜ: Gözenekleri kırmızıysa veya kesilince mavileşiyorsa tüketmeyin.",
        "warnings_en": "Reject any bolete with red pores or blue bruising.",
        "source": "DanishFungi / TR Mycology Core",
    },
    # ==================== DEADLY PLANTS (PLANTAE) ====================
    {
        "kingdom": "Plantae",
        "scientific_name": "Conium maculatum",
        "common_name_tr": "Baldıran / Ağu Otu / Yılan Maydanozu",
        "common_name_en": "Poison Hemlock",
        "family": "Apiaceae",
        "genus": "Conium",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "leaf_arrangement": "finely_divided_fern_like",
        "odor": "foul_mousey_urine",
        "habitat": "Ditches, roadsides, damp waste ground across Türkiye",
        "substrate": "moist_soil",
        "symptoms_toxin": "CONIINE ALKALOID: Ayaklardan yukarı tırmanan ilerleyici kas felci, konuşma/yutma kaybı ve SOLUNUM DURMASIYLA ÖLÜM (Sokrates zehri). Kazaen yutulduğunda bilinç açıkken diyafram felç olur!",
        "lookalikes": ["Daucus carota", "Petroselinum crispum", "Anthriscus cerefolium"],
        "key_diff_tr": "1) Gövdesi TAMAMEN TÜYSÜZDÜR ve alt kısımlarında MOR/KIRMIZI BENEKLER (kan lekeleri gibi) vardır; 2) Yaprağı ezildiğinde ağır FARE İDRARI / KÖTÜ KOKU yayar. Yabani havuç (Daucus) gövdesi tüylüdür ve ezilince tatlı havuç kokar.",
        "key_diff_en": "1) Smooth HAIRLESS hollow stem with distinctive PURPLE/RED blotches; 2) Foul mousy-urine odor when crushed. Wild carrot has hairy stems and carrot scent.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: Maydanozgiller (şemsiye çiçekliler) familyasında kök ve yapraklar yabani havuç/maydanozla ölümcül şekilde karışır! Benekli tüysüz gövdeli hiçbir şemsiye bitkisini ellemeyin/yemeyin.",
        "warnings_en": "DEADLY TOXIC: Apiaceae (umbellifer) family member causing fatal ascending respiratory paralysis.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Colchicum autumnale",
        "common_name_tr": "Acı Çiğdem / Güz Çiğdemi / Kalkgit",
        "common_name_en": "Autumn Crocus / Meadow Saffron",
        "family": "Colchicaceae",
        "genus": "Colchicum",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "leaf_arrangement": "basal_rosette_glossy_strap",
        "odor": "none_odorless",
        "habitat": "Moist meadows and mountain pastures (Türkiye & Europe)",
        "substrate": "meadow_soil",
        "symptoms_toxin": "COLCHICINE (KOLŞİSİN) — ÖZGÜL ANTİDOTU YOKTUR! Hücre bölünmesini durdurur; şiddetli kanlı ishal, çoklu organ yetmezliği, kemik iliği çökmesi ve kalp durması.",
        "lookalikes": ["Allium ursinum"],
        "key_diff_tr": "Yaprağı ezildiğinde KESKİN SARIMSAK / SOĞAN KOKUSU VERMEZ ve tek yaprak sapı üzerinde değil tabandan rozet gibi bir arada çıkar. (Yabani sarımsak belirgin sarımsak kokuludur!)",
        "key_diff_en": "NO garlic/onion odor when crushed! Multiple broad leaves emerge together from a sheath (Wild garlic smells strongly of garlic with 1 leaf per petiole).",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ (ANTİDOTU YOK!): Bahar aylarında her yıl yabani sarımsak sanılarak yenmesi nedeniyle ölümlere yol açar!",
        "warnings_en": "DEADLY TOXIC (No specific antidote): Frequently mistaken for wild garlic in spring!",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Atropa belladonna",
        "common_name_tr": "Güzelavrat Otu / Kurtböğürtleni",
        "common_name_en": "Deadly Nightshade",
        "family": "Solanaceae",
        "genus": "Atropa",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "leaf_arrangement": "alternate_or_unequal_pairs",
        "odor": "unpleasant_herbaceous",
        "habitat": "Woodland edges, clearings across Northern/Western Türkiye",
        "substrate": "calcareous_soil",
        "symptoms_toxin": "ATROPINE, HYOSCYAMINE, SCOPOLAMINE (Antikolinerjik Toksidrom): Aşırı gözbebeği büyümesi (midriyazis), kuru sıcak kırmızı cilt, yüksek ateş, taşikardi, halüsinasyon ve solunum durması.",
        "lookalikes": ["Vaccinium myrtillus"],
        "key_diff_tr": "Parlak siyah kiraz büyüklüğünde meyveler 5 YILDIZLI ÇANAK YAPRAK üzerinde TEK TEK durur (salkım halinde değildir) ve tatları aldatıcı şekilde hafif tatlıdır!",
        "key_diff_en": "Glossy black berries sit singly on a 5-pointed star-shaped green calyx; poisonous in small counts (2-5 berries fatal in children).",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: Özellikle çocuklarda 2-5 meyvesi bile ölümcüldür! Yaban mersiniyle (Vaccinium) karıştırmayın.",
        "warnings_en": "DEADLY TOXIC: Just 2-5 berries can be fatal in children.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Datura stramonium",
        "common_name_tr": "Boru Çiçeği / Şeytan Elması / Tatula",
        "common_name_en": "Jimsonweed / Thorn Apple",
        "family": "Solanaceae",
        "genus": "Datura",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "leaf_arrangement": "alternate_lobed",
        "odor": "foul_rank",
        "habitat": "Disturbed fields, roadsides, ruins",
        "substrate": "soil",
        "symptoms_toxin": "TROPE ALKALOIDS (Scopolamine / Atropine): Ciddi antikolinerjik deliryum, görme bozukluğu, taşikardi, konvülziyon ve koma.",
        "lookalikes": [],
        "key_diff_tr": "Beyaz boru/trompet şeklinde dik çiçekler ve DİKENLİ CEVİZ BÜYÜKLÜĞÜNDE MEYVE KAPSÜLÜ (tohumları haşhaşa benzeyebilir!).",
        "key_diff_en": "Large white trumpet flowers and spiny egg-shaped seed capsule containing black kidney-shaped seeds.",
        "warnings_tr": "ÖLÜMCÜL ZEHİRLİ: Bütün kısımları (özellikle tohumları) aşırı toksiktir.",
        "warnings_en": "DEADLY TOXIC: All plant parts (especially seeds) cause severe anticholinergic poisoning.",
        "source": "TR/EU Toxicology Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Nerium oleander",
        "common_name_tr": "Zakkum / Ağu Çalısı",
        "common_name_en": "Oleander",
        "family": "Apocynaceae",
        "genus": "Nerium",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "latex_bruising": "milky_white_sap",
        "leaf_arrangement": "whorled_in_threes_leathery",
        "odor": "faint_or_none",
        "habitat": "Mediterranean & Aegean coastal valleys, parks, roadsides across Türkiye",
        "substrate": "dry_rocky_stream_beds",
        "symptoms_toxin": "OLEANDRIN & NERIOSIDE (Kardiyak glikozid): Ölümcül ventriküler aritmi, bradikardi, hiperkalemi, ani kalp durması.",
        "lookalikes": ["Laurus nobilis"],
        "key_diff_tr": "Dallarında 3'lü halka şeklinde çıkan dar mızraksı DERİMSİ YAPRAKLAR ve kesildiğinde SÜTLÜ BEYAZ ÖZSU vardır (Defne yaprağı aromatik kokar, sütsüzdür ve yaprakları almaşıktır!).",
        "key_diff_en": "Whorled leathery lance-shaped leaves exuding thick white latex when snapped; Bay laurel leaves are alternate, non-milky, and fragrant.",
        "warnings_tr": "ÖLÜMCÜL KARDİYOTOKSİK: Zakkum dallarını ET ŞİŞİ OLARAK KULLANMAK veya YAKIP DUMANINI SOLUMAK dahi ölüme yol açabilir!",
        "warnings_en": "DEADLY CARDIOTOXIC: Do NOT use branches as skewers for cooking food or burn as firewood!",
        "source": "TR Toxicology Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Digitalis purpurea",
        "common_name_tr": "Yüksük Otu",
        "common_name_en": "Foxglove",
        "family": "Plantaginaceae",
        "genus": "Digitalis",
        "edibility": "deadly_toxic",
        "toxicity_level": 3,
        "leaf_arrangement": "basal_rosette_woolly",
        "odor": "mild_bitter",
        "habitat": "Acidic clearings and mountain slopes",
        "substrate": "acidic_soil",
        "symptoms_toxin": "DIGITOXIN / DIGOXIN: Ölümcül kardiyak glikozid toksisitesi (AV blok, bradikardi, sarı görme, kalp durması).",
        "lookalikes": ["Symphytum officinale"],
        "key_diff_tr": "Çiçek açmadan önceki rozet yaprakları karakafes veya adaçayı ile karıştırılabilir; alt yüzü yumuşak tüylü ve ağsı damarlıdır.",
        "key_diff_en": "Basal woolly leaves before flowering can be mistaken for comfrey or borage; purple/yellow tubular flowers later.",
        "warnings_tr": "ÖLÜMCÜL KARDİYOTOKSİK: Digoksin etken maddesinin kaynağıdır; çay olarak içilmesi ölüme neden olur.",
        "warnings_en": "DEADLY CARDIOTOXIC: Source of digitalis glycosides.",
        "source": "TR/EU Toxicology Core",
    },
    # ==================== CONDITIONAL / MEDICINAL PLANTS WITH SAFETY WARNINGS ====================
    {
        "kingdom": "Plantae",
        "scientific_name": "Allium ursinum",
        "common_name_tr": "Yabani Sarımsak / Ayı Sarımsağı",
        "common_name_en": "Wild Garlic / Ramsons",
        "family": "Amaryllidaceae",
        "genus": "Allium",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "leaf_arrangement": "basal_single_petiole",
        "odor": "strong_garlic_pungent",
        "habitat": "Damp deciduous woodland floors",
        "substrate": "rich_humus",
        "symptoms_toxin": "Kendisi yenilebilir ancak her bahar ÖLÜMCÜL Colchicum autumnale (Acı Çiğdem) ve Convallaria majalis (İnci Çiçeği) ile karıştırılarak ölümlere yol açar!",
        "lookalikes": ["Colchicum autumnale"],
        "key_diff_tr": "KURAL: HER TEK YAPRAĞI TEK TEK KOKLAYIN — Acı çiğdem kokusuzdur ve yaprakları kalın tabandan demet çıkar. Parmaklarınızdaki eski sarımsak kokusunu yıkayıp yeni yaprağı test edin!",
        "key_diff_en": "Must confirm strong garlic scent ON EVERY INDIVIDUAL LEAF and single stem per leaf; rule out odorless deadly Colchicum autumnale.",
        "warnings_tr": "ÖLÜMCÜL İKİZ KİLİDİ (ACI ÇİĞDEM RİSKİ): Acı çiğdem (Colchicum) içinde kolşisin bulunur ve antidotu yoktur!",
        "warnings_en": "DEADLY LOOKALIKE LOCK: Check each leaf separately for pungent garlic smell.",
        "source": "TR/EU Ethnobotany Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Daucus carota",
        "common_name_tr": "Yabani Havuç",
        "common_name_en": "Wild Carrot / Queen Anne's Lace",
        "family": "Apiaceae",
        "genus": "Daucus",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "pregnancy_child_unsafe": 1,
        "leaf_arrangement": "finely_divided",
        "odor": "sweet_carrot",
        "habitat": "Sunny dry meadows",
        "substrate": "soil",
        "symptoms_toxin": "Kendisi köküyle bilinse de ÖLÜMCÜL Baldıran (Conium maculatum) ile aynı şemsiye çiçekli familyadandır!",
        "lookalikes": ["Conium maculatum"],
        "key_diff_tr": "Yabani havucun sapı SERT TÜYLÜDÜR ('Queen's hairy legs'), mor beneği YOKTUR, kökü ve yaprağı belirgin TATLI HAVUÇ KOKAR. Tüysüz + mor benekli + kötü kokulu ise ÖLÜMCÜL BALDIRAN'dır!",
        "key_diff_en": "Hairy green stem with NO purple blotches and sweet carrot smell. Hairless purple-blotched mousey-smelling stems are FATAL Conium maculatum!",
        "warnings_tr": "HAMİLELİK UYARISI (tohumları rahim kasılması yapabilir) & ÖLÜMCÜL BALDIRAN KİLİDİ: Şemsiye çiçeklilerde %100 kesinlik yoksa ASLA tüketmeyin.",
        "warnings_en": "Pregnancy caution + fatal Poison Hemlock lookalike lock.",
        "source": "TR/EU Ethnobotany Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Urtica dioica",
        "common_name_tr": "Büyük Isırgan Otu",
        "common_name_en": "Stinging Nettle",
        "family": "Urticaceae",
        "genus": "Urtica",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "requires_cooking": 1,
        "pregnancy_child_unsafe": 1,
        "leaf_arrangement": "opposite_serrated_heart",
        "odor": "green_herbaceous",
        "habitat": "Nitrogen-rich soils, gardens, stream banks across Türkiye",
        "substrate": "rich_soil",
        "symptoms_toxin": "ÇİĞ YAPRAK YAKICI TÜYLERİ (histamin/formik asit) ağız ve boğaz ödemi yapar — MUTLAKA HAŞLANMALI / PİŞİRİLMELİDİR. Gebelikte önerilmez; kan sulandırıcı ve diyabet ilaçlarıyla etkileşir.",
        "lookalikes": [],
        "key_diff_tr": "Karşılıklı dizilmiş testere dişli kalp yapraklar ve gövdede dokununca yakan ince saydam tüyler.",
        "key_diff_en": "Opposite coarsely toothed leaves with stinging trichomes. Must boil/cook before eating.",
        "warnings_tr": "PİŞİRME GEREKLİ (HAM TAHRİŞ EDİCİ) & GEBELİK UYARISI: Sadece körpe sürgünler kaynatılarak kullanılır.",
        "warnings_en": "REQUIRES COOKING (raw hairs cause severe oral irritation); avoid in pregnancy.",
        "source": "TR Ethnobotany Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Sambucus nigra",
        "common_name_tr": "Kara Mürver / Ağaç Mürveri",
        "common_name_en": "Black Elderberry",
        "family": "Adoxaceae",
        "genus": "Sambucus",
        "edibility": "conditional_edible",
        "toxicity_level": 2,
        "requires_cooking": 1,
        "pregnancy_child_unsafe": 1,
        "leaf_arrangement": "opposite_pinnate",
        "odor": "pungent_leaf",
        "habitat": "Hedgerows, woodland margins",
        "substrate": "soil",
        "symptoms_toxin": "SAMBUNIGRIN (Siyanojenik glikozid): HAM/OLGUNLAŞMAMIŞ meyveler, kabuk, sap ve yapraklar SİYANÜR ÖNCÜLÜ toksin içerir ve kusma/zehirlenme yapar! Ayrıca otsu Yer Mürveri (Sambucus ebulus) zehirlidir.",
        "lookalikes": ["Atropa belladonna"],
        "key_diff_tr": "Sadece odunsu ağaççık halindeki tam olgun siyah meyveler SÜZÜLÜP İYİCE KAYNATILARAK ısıya duyarlı glikozid parçalandıktan sonra değerlendirilir; yaprak/sap zehirlidir.",
        "key_diff_en": "Woody shrub; RAW berries, seeds, bark, and leaves contain cyanogenic glycosides — MUST COOK thoroughly; avoid dwarf Sambucus ebulus.",
        "warnings_tr": "HAM ZEHİRLİ (PİŞİRME ZORUNLU) & ÇOCUK/HAMİLE KONTRENDİKE: Otsu yer mürveriyle (dik duran meyveler) karıştırmayın.",
        "warnings_en": "TOXIC WHEN RAW; thorough cooking required for ripe berries only; leaves/stems toxic.",
        "source": "NOMAD / TR Ethnobotany",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Hypericum perforatum",
        "common_name_tr": "Sarı Kantaron / Binbirdelik Otu",
        "common_name_en": "St. John's Wort",
        "family": "Hypericaceae",
        "genus": "Hypericum",
        "edibility": "medicinal_external",
        "toxicity_level": 2,
        "pregnancy_child_unsafe": 1,
        "leaf_arrangement": "opposite_translucent_dots",
        "odor": "resinous_balsamic",
        "habitat": "Sunny meadows and slopes across Türkiye",
        "substrate": "dry_soil",
        "symptoms_toxin": "KRİTİK İLAÇ ETKİLEŞİMİ (CYP3A4 & Serotonin Sendromu): Antidepresanlar (SSRI), Warfarin/Coumadin, Digoksin, doğum kontrol hapları ve organ nakli ilaçlarının etkisini bozar veya ölümcül serotonin krizi yapar!",
        "lookalikes": [],
        "key_diff_tr": "Yaprağı güneşe tutulduğunda ışık geçiren yüzlerce minik nokta (delik) görünür ve 5 sarı taç yaprak ezilince koyu kırmızı sıvı (hiperisin) çıkar.",
        "key_diff_en": "Opposite leaves with translucent oil glands (perforated look against light); yellow flowers stain fingers red.",
        "warnings_tr": "İLAÇ ETKİLEŞİM KALKANI & FOTOSENSİTİVİTE: Yalnızca geleneksel harici yağ kullanımında bilinir; dahili kullanımda hayat kurtarıcı ilaçları etkisizleştirir ve güneş yanığı yapar.",
        "warnings_en": "MAJOR DRUG INTERACTION (induces CYP450, nullifies warfarin/digoxin/birth control; risk of serotonin syndrome with SSRIs).",
        "source": "NOMAD / Pharmacognosy Core",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Aloe vera",
        "common_name_tr": "Aloe Vera / Sarısabır",
        "common_name_en": "Aloe Vera",
        "family": "Asphodelaceae",
        "genus": "Aloe",
        "edibility": "medicinal_external",
        "toxicity_level": 1,
        "pregnancy_child_unsafe": 1,
        "latex_bruising": "yellow_bitter_latex_under_rind",
        "leaf_arrangement": "succulent_rosette",
        "odor": "mild_green",
        "habitat": "Cultivated / warm Mediterranean climates",
        "substrate": "sandy_soil",
        "symptoms_toxin": "Dış kabuğun hemen altındaki SARI LATEKS (aloin) şiddetli kramp, ishal ve gebelikte düşüğe/böbrek tahrişine yol açar.",
        "lookalikes": [],
        "key_diff_tr": "Yalnızca yaprak ortasındaki berrak şeffaf jel yüzeysel 1. derece güneş/yanık yatıştırmada haricen bilinir; sarı özsu ve ağızdan alımdan kaçınılmalıdır.",
        "key_diff_en": "Topical clear inner gel for minor superficial burns; avoid yellow rind latex orally (laxative cramps, pregnancy hazard).",
        "warnings_tr": "HARİCİ KULLANIM (YANIK): Açık derin yaralara steril tıbbi örtü yerine sürülmez; sarı lateks ağızdan alınmaz.",
        "warnings_en": "Topical only; do not apply to deep open wounds or ingest yellow latex.",
        "source": "NOMAD Natural Remedies",
    },
    {
        "kingdom": "Plantae",
        "scientific_name": "Taraxacum officinale",
        "common_name_tr": "Karahindiba / Radika",
        "common_name_en": "Common Dandelion",
        "family": "Asteraceae",
        "genus": "Taraxacum",
        "edibility": "conditional_edible",
        "toxicity_level": 1,
        "latex_bruising": "white_milky_sap",
        "leaf_arrangement": "basal_rosette_jagged_lion_teeth",
        "odor": "bitter_milky",
        "habitat": "Lawns, fields, meadows worldwide",
        "substrate": "soil",
        "symptoms_toxin": "Safra yolu tıkanıklığında kontrendikedir; kirli yol kenarlarından toplananlar ağır metal/herbisit biriktirir.",
        "lookalikes": [],
        "key_diff_tr": "Dalsız TEK BOŞ BORU SAP üzerinde TEK BİR SARI ÇİÇEK başı ve kırıldığında sütlü özsu (sağlıklı karahindibada sap tamamen tüysüz ve çiçeksiz rozetten tek fırlar).",
        "key_diff_en": "Unbranched hollow milky stem with a single yellow flower head arising directly from jagged hairless basal rosette.",
        "warnings_tr": "SAFRA TAŞI/TIKAMASI & HERBİSİT UYARISI: Tarım ilacı veya yol kenarı egzoz maruziyeti olan alanlardan toplamayın.",
        "warnings_en": "Avoid roadsides/sprayed lawns; caution with bile duct obstruction.",
        "source": "TR Ethnobotany Core",
    },
]


def ensure_flora_schema(conn: sqlite3.Connection) -> None:
    try:
        conn.execute("PRAGMA journal_mode=WAL")
    except Exception:
        pass
    conn.execute("PRAGMA synchronous=NORMAL")
    conn.execute("PRAGMA temp_store=MEMORY")
    conn.execute("PRAGMA cache_size=-32000")

    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL DEFAULT ''
        )
        """
    )
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS species (
            id INTEGER PRIMARY KEY,
            kingdom TEXT NOT NULL DEFAULT 'Plantae',
            scientific_name TEXT NOT NULL UNIQUE,
            common_name_tr TEXT NOT NULL DEFAULT '',
            common_name_en TEXT NOT NULL DEFAULT '',
            family TEXT NOT NULL DEFAULT '',
            genus TEXT NOT NULL DEFAULT '',
            edibility TEXT NOT NULL DEFAULT 'unknown',
            toxicity_level INTEGER NOT NULL DEFAULT 3,
            requires_cooking INTEGER NOT NULL DEFAULT 0,
            pregnancy_child_unsafe INTEGER NOT NULL DEFAULT 0,
            spore_print TEXT NOT NULL DEFAULT '',
            gill_type TEXT NOT NULL DEFAULT '',
            ring_volva TEXT NOT NULL DEFAULT '',
            latex_bruising TEXT NOT NULL DEFAULT '',
            leaf_arrangement TEXT NOT NULL DEFAULT '',
            odor TEXT NOT NULL DEFAULT '',
            habitat TEXT NOT NULL DEFAULT '',
            substrate TEXT NOT NULL DEFAULT '',
            symptoms_toxin TEXT NOT NULL DEFAULT '',
            lookalike_ids TEXT NOT NULL DEFAULT '[]',
            key_diff_tr TEXT NOT NULL DEFAULT '',
            key_diff_en TEXT NOT NULL DEFAULT '',
            warnings_tr TEXT NOT NULL DEFAULT '',
            warnings_en TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT '',
            image_ref TEXT NOT NULL DEFAULT '',
            search_norm TEXT NOT NULL DEFAULT ''
        )
        """
    )
    conn.execute(
        """
        CREATE VIRTUAL TABLE IF NOT EXISTS species_fts USING fts5(
            scientific_name,
            common_name_tr,
            common_name_en,
            family,
            symptoms_toxin,
            key_diff_tr,
            habitat,
            search_norm,
            content='species',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        )
        """
    )
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS lookalikes (
            id INTEGER PRIMARY KEY,
            species_id INTEGER NOT NULL,
            lookalike_species_id INTEGER NOT NULL,
            danger_note_tr TEXT NOT NULL DEFAULT '',
            danger_note_en TEXT NOT NULL DEFAULT '',
            UNIQUE(species_id, lookalike_species_id)
        )
        """
    )
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS species_vectors (
            species_id INTEGER PRIMARY KEY,
            vec BLOB NOT NULL
        )
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS species_ai AFTER INSERT ON species BEGIN
            INSERT INTO species_fts(rowid, scientific_name, common_name_tr, common_name_en, family, symptoms_toxin, key_diff_tr, habitat, search_norm)
            VALUES (new.id, new.scientific_name, new.common_name_tr, new.common_name_en, new.family, new.symptoms_toxin, new.key_diff_tr, new.habitat, new.search_norm);
        END
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS species_ad AFTER DELETE ON species BEGIN
            INSERT INTO species_fts(species_fts, rowid, scientific_name, common_name_tr, common_name_en, family, symptoms_toxin, key_diff_tr, habitat, search_norm)
            VALUES ('delete', old.id, old.scientific_name, old.common_name_tr, old.common_name_en, old.family, old.symptoms_toxin, old.key_diff_tr, old.habitat, old.search_norm);
        END
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS species_au AFTER UPDATE ON species BEGIN
            INSERT INTO species_fts(species_fts, rowid, scientific_name, common_name_tr, common_name_en, family, symptoms_toxin, key_diff_tr, habitat, search_norm)
            VALUES ('delete', old.id, old.scientific_name, old.common_name_tr, old.common_name_en, old.family, old.symptoms_toxin, old.key_diff_tr, old.habitat, old.search_norm);
            INSERT INTO species_fts(rowid, scientific_name, common_name_tr, common_name_en, family, symptoms_toxin, key_diff_tr, habitat, search_norm)
            VALUES (new.id, new.scientific_name, new.common_name_tr, new.common_name_en, new.family, new.symptoms_toxin, new.key_diff_tr, new.habitat, new.search_norm);
        END
        """
    )
    conn.execute("CREATE INDEX IF NOT EXISTS idx_species_kingdom ON species(kingdom)")
    conn.execute("CREATE INDEX IF NOT EXISTS idx_species_edibility ON species(edibility, toxicity_level)")
    conn.execute("CREATE INDEX IF NOT EXISTS idx_species_sciname ON species(scientific_name)")


def build_species_norm(r: dict) -> str:
    fields = [
        fold_tr(str(r.get("scientific_name") or "")),
        fold_tr(str(r.get("common_name_tr") or "")),
        fold_tr(str(r.get("common_name_en") or "")),
        fold_tr(str(r.get("family") or "")),
        fold_tr(str(r.get("genus") or "")),
        fold_tr(str(r.get("edibility") or "")),
        fold_tr(str(r.get("gill_type") or "")),
        fold_tr(str(r.get("spore_print") or "")),
        fold_tr(str(r.get("ring_volva") or "")),
        fold_tr(str(r.get("odor") or "")),
        fold_tr(str(r.get("leaf_arrangement") or "")),
        fold_tr(str(r.get("habitat") or "")),
        fold_tr(str(r.get("substrate") or "")),
        fold_tr(str(r.get("symptoms_toxin") or "")[:240]),
        fold_tr(str(r.get("key_diff_tr") or "")[:200]),
    ]
    return " ".join(x for x in fields if x)


def seed_curated_flora_fungi(conn: sqlite3.Connection) -> int:
    count = 0
    for item in CURATED_SPECIES:
        norm = build_species_norm(item)
        lookalikes_json = json.dumps(item.get("lookalikes") or [], ensure_ascii=False)
        existing = conn.execute("SELECT id FROM species WHERE scientific_name=?", (item["scientific_name"],)).fetchone()
        vals = (
            item["kingdom"],
            item["scientific_name"],
            item.get("common_name_tr", ""),
            item.get("common_name_en", ""),
            item.get("family", ""),
            item.get("genus", ""),
            item.get("edibility", "unknown"),
            int(item.get("toxicity_level", 3)),
            int(item.get("requires_cooking", 0)),
            int(item.get("pregnancy_child_unsafe", 0)),
            item.get("spore_print", ""),
            item.get("gill_type", ""),
            item.get("ring_volva", ""),
            item.get("latex_bruising", ""),
            item.get("leaf_arrangement", ""),
            item.get("odor", ""),
            item.get("habitat", ""),
            item.get("substrate", ""),
            item.get("symptoms_toxin", ""),
            lookalikes_json,
            item.get("key_diff_tr", ""),
            item.get("key_diff_en", ""),
            item.get("warnings_tr", ""),
            item.get("warnings_en", ""),
            item.get("source", "TR/EU Toxicology Core"),
            item.get("image_ref", ""),
            norm,
        )
        if existing:
            conn.execute(
                """
                UPDATE species SET
                    kingdom=?, common_name_tr=?, common_name_en=?, family=?, genus=?, edibility=?,
                    toxicity_level=?, requires_cooking=?, pregnancy_child_unsafe=?, spore_print=?,
                    gill_type=?, ring_volva=?, latex_bruising=?, leaf_arrangement=?, odor=?,
                    habitat=?, substrate=?, symptoms_toxin=?, lookalike_ids=?, key_diff_tr=?,
                    key_diff_en=?, warnings_tr=?, warnings_en=?, source=?, search_norm=?
                WHERE id=?
                """,
                vals[0:1] + vals[2:25] + (vals[26], existing[0]),
            )
        else:
            conn.execute(
                """
                INSERT INTO species (
                    kingdom, scientific_name, common_name_tr, common_name_en, family, genus, edibility,
                    toxicity_level, requires_cooking, pregnancy_child_unsafe, spore_print, gill_type,
                    ring_volva, latex_bruising, leaf_arrangement, odor, habitat, substrate,
                    symptoms_toxin, lookalike_ids, key_diff_tr, key_diff_en, warnings_tr,
                    warnings_en, source, image_ref, search_norm
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                vals,
            )
            count += 1

    # Populate normalized bidirectional lookalikes cross-reference table
    name_to_id = dict(conn.execute("SELECT scientific_name, id FROM species").fetchall())
    for item in CURATED_SPECIES:
        sid = name_to_id.get(item["scientific_name"])
        if not sid:
            continue
        for twin in item.get("lookalikes") or []:
            tid = name_to_id.get(twin)
            if tid and tid != sid:
                conn.execute(
                    """
                    INSERT OR IGNORE INTO lookalikes (species_id, lookalike_species_id, danger_note_tr, danger_note_en)
                    VALUES (?, ?, ?, ?)
                    """,
                    (sid, tid, item.get("key_diff_tr", ""), item.get("key_diff_en", "")),
                )
    return count


def ingest_danish_fungi_zip(conn: sqlite3.Connection, zip_path: Path) -> int:
    existing = {
        r[0]: (r[1], r[2])
        for r in conn.execute("SELECT scientific_name, id, image_ref FROM species").fetchall()
    }
    species_map: dict[str, dict] = {}
    with zipfile.ZipFile(zip_path, "r") as zf:
        for fname in zf.namelist():
            if not fname.endswith(".csv") or "__MACOSX" in fname:
                continue
            with zf.open(fname, "r") as fh:
                reader = csv.DictReader(io.TextIOWrapper(fh, encoding="utf-8", errors="ignore"))
                for row in reader:
                    sci = (row.get("species") or row.get("scientificName") or "").strip()
                    if not sci:
                        continue
                    sci_short = " ".join(sci.split()[:2]) if sci[0].isupper() else sci
                    img_rel = (row.get("image_path") or "").strip()
                    pois_raw = str(row.get("poisonous") or "").strip()
                    is_pois = pois_raw == "1"
                    if sci_short not in species_map:
                        species_map[sci_short] = {
                            "scientific_name": sci_short,
                            "family": (row.get("family") or "").strip(),
                            "genus": (row.get("genus") or "").strip(),
                            "habitat": (row.get("Habitat") or "").strip(),
                            "substrate": (row.get("Substrate") or row.get("MetaSubstrate") or "").strip(),
                            "poisonous": is_pois,
                            "image_ref": img_rel,
                        }
                    else:
                        cur = species_map[sci_short]
                        cur["poisonous"] = cur["poisonous"] or is_pois
                        if not cur["image_ref"] and img_rel:
                            cur["image_ref"] = img_rel

    added = 0
    for sci, rec in species_map.items():
        if sci in existing:
            sid, old_img = existing[sci]
            if not old_img and rec["image_ref"]:
                conn.execute("UPDATE species SET image_ref=? WHERE id=?", (rec["image_ref"], sid))
            continue
        is_pois = rec["poisonous"]
        edibility = "deadly_toxic" if is_pois else "unknown"
        tox_lvl = 3 if is_pois else 2
        w_tr = (
            "DANISHFUNGI ZEHİRLİ TÜR KAYDI: Bu mantar türü FungiCLEF / DanishFungi veri setinde zehirli (poisonous=1) olarak işaretlenmiştir. ASLA tüketmeyin!"
            if is_pois
            else "Yalnızca botanik/mikolojik gözlem kaydı (DanishFungi DF20). Yenilebilirlik garantisi YOKTUR; ölümcül ikizlerle karışabilir."
        )
        w_en = (
            "DanishFungi flagged POISONOUS species (poisonous=1). Do NOT ingest."
            if is_pois
            else "Observation taxonomy record from DanishFungi. Unknown/unverified edibility — never assume safe."
        )
        row_dict = {
            "kingdom": "Fungi",
            "scientific_name": sci,
            "common_name_tr": "",
            "common_name_en": "",
            "family": rec["family"],
            "genus": rec["genus"],
            "edibility": edibility,
            "toxicity_level": tox_lvl,
            "habitat": rec["habitat"],
            "substrate": rec["substrate"],
            "warnings_tr": w_tr,
            "warnings_en": w_en,
            "source": "DanishFungi / FungiCLEF",
            "image_ref": rec["image_ref"],
        }
        norm = build_species_norm(row_dict)
        conn.execute(
            """
            INSERT OR IGNORE INTO species (
                kingdom, scientific_name, common_name_tr, common_name_en, family, genus,
                edibility, toxicity_level, habitat, substrate, warnings_tr, warnings_en,
                source, image_ref, search_norm
            ) VALUES (?, ?, '', '', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                "Fungi", sci, rec["family"], rec["genus"], edibility, tox_lvl,
                rec["habitat"], rec["substrate"], w_tr, w_en,
                "DanishFungi / FungiCLEF", rec["image_ref"], norm,
            ),
        )
        added += 1
    return added


def ingest_nomad_remedies(conn: sqlite3.Connection, json_path: Path) -> int:
    data = json.loads(json_path.read_text(encoding="utf-8", errors="ignore"))
    remedies = data.get("remedies") or []
    added = 0
    for r in remedies:
        name = str(r.get("name") or "").strip()
        commons = r.get("commonNames") or []
        sci = str(commons[0]).strip() if commons else name
        if not sci:
            continue
        exists = conn.execute("SELECT id FROM species WHERE scientific_name=?", (sci,)).fetchone()
        if exists:
            continue
        cautions = str(r.get("cautions") or "").strip()
        uses = str(r.get("uses") or "").strip()
        row_dict = {
            "kingdom": "Plantae",
            "scientific_name": sci,
            "common_name_tr": name,
            "common_name_en": name,
            "edibility": "medicinal_external",
            "toxicity_level": 2,
            "pregnancy_child_unsafe": 1 if "pregnan" in cautions.lower() else 0,
            "warnings_tr": f"Project NOMAD Etno-botanik Kaydı (İngilizce referans): {cautions or uses}",
            "warnings_en": f"{uses}\n⚠ {cautions}".strip(),
            "source": "Project NOMAD",
        }
        norm = build_species_norm(row_dict)
        conn.execute(
            """
            INSERT OR IGNORE INTO species (
                kingdom, scientific_name, common_name_tr, common_name_en, edibility, toxicity_level,
                pregnancy_child_unsafe, warnings_tr, warnings_en, source, search_norm
            ) VALUES ('Plantae', ?, ?, ?, 'medicinal_external', 2, ?, ?, ?, 'Project NOMAD', ?)
            """,
            (sci, name, name, row_dict["pregnancy_child_unsafe"], row_dict["warnings_tr"], row_dict["warnings_en"], norm),
        )
        added += 1
    return added


def update_meta(conn: sqlite3.Connection, sources: list[str]) -> int:
    total = int(conn.execute("SELECT COUNT(*) FROM species").fetchone()[0])
    fungi_cnt = int(conn.execute("SELECT COUNT(*) FROM species WHERE kingdom='Fungi'").fetchone()[0])
    plant_cnt = int(conn.execute("SELECT COUNT(*) FROM species WHERE kingdom='Plantae'").fetchone()[0])
    deadly_cnt = int(conn.execute("SELECT COUNT(*) FROM species WHERE edibility IN ('deadly_toxic','toxic')").fetchone()[0])
    twin_cnt = int(conn.execute("SELECT COUNT(*) FROM lookalikes").fetchone()[0])
    conn.executemany(
        "INSERT OR REPLACE INTO meta(key, value) VALUES (?, ?)",
        [
            ("schema_version", "1"),
            ("total_count", str(total)),
            ("fungi_count", str(fungi_cnt)),
            ("plant_count", str(plant_cnt)),
            ("deadly_toxic_count", str(deadly_cnt)),
            ("lookalike_links", str(twin_cnt)),
            ("updated_epoch", str(int(time.time()))),
            ("sources", ",".join(sources)),
        ],
    )
    return total


def compile_flora_database(
    db_path: Path,
    danish_zip: Path | None = None,
    nomad_json: Path | None = None,
    rebuild: bool = False,
) -> dict:
    db_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = db_path.with_suffix(".db.tmp") if rebuild else db_path
    if rebuild and tmp_path.exists():
        tmp_path.unlink()

    conn = sqlite3.connect(str(tmp_path), timeout=30.0)
    ensure_flora_schema(conn)
    sources = ["TR_EU_Toxicology_Core"]
    added_seed = seed_curated_flora_fungi(conn)
    added_fungi = 0
    added_nomad = 0

    if danish_zip and danish_zip.is_file():
        added_fungi = ingest_danish_fungi_zip(conn, danish_zip)
        sources.append("DanishFungi2024")
    if nomad_json and nomad_json.is_file():
        added_nomad = ingest_nomad_remedies(conn, nomad_json)
        sources.append("Project_NOMAD")

    total = update_meta(conn, sources)
    conn.commit()
    conn.execute("INSERT INTO species_fts(species_fts) VALUES('optimize')")
    conn.commit()
    conn.close()

    if rebuild and tmp_path != db_path:
        os.replace(tmp_path, db_path)

    return {
        "ok": True,
        "db_path": str(db_path),
        "total": total,
        "added_seed": added_seed,
        "added_fungi": added_fungi,
        "added_nomad": added_nomad,
        "size_bytes": db_path.stat().st_size if db_path.is_file() else 0,
    }


def _row_to_species(r: tuple) -> dict:
    return {
        "id": r[0],
        "kingdom": r[1],
        "scientific_name": r[2],
        "common_name_tr": r[3],
        "common_name_en": r[4],
        "family": r[5],
        "genus": r[6],
        "edibility": r[7],
        "toxicity_level": r[8],
        "requires_cooking": bool(r[9]),
        "pregnancy_child_unsafe": bool(r[10]),
        "spore_print": r[11],
        "gill_type": r[12],
        "ring_volva": r[13],
        "latex_bruising": r[14],
        "leaf_arrangement": r[15],
        "odor": r[16],
        "habitat": r[17],
        "substrate": r[18],
        "symptoms_toxin": r[19],
        "lookalike_names": json.loads(r[20] or "[]"),
        "key_diff_tr": r[21],
        "key_diff_en": r[22],
        "warnings_tr": r[23],
        "warnings_en": r[24],
        "source": r[25],
        "image_ref": r[26],
        "deadly_lookalikes": [],
    }


SPECIES_COLS = (
    "s.id, s.kingdom, s.scientific_name, s.common_name_tr, s.common_name_en, s.family, s.genus, "
    "s.edibility, s.toxicity_level, s.requires_cooking, s.pregnancy_child_unsafe, s.spore_print, "
    "s.gill_type, s.ring_volva, s.latex_bruising, s.leaf_arrangement, s.odor, s.habitat, s.substrate, "
    "s.symptoms_toxin, s.lookalike_ids, s.key_diff_tr, s.key_diff_en, s.warnings_tr, s.warnings_en, "
    "s.source, s.image_ref"
)


def _attach_deadly_lookalikes(conn: sqlite3.Connection, results: list[dict]) -> None:
    if not results:
        return
    ids = [r["id"] for r in results]
    ph = ",".join("?" for _ in ids)
    rows = conn.execute(
        f"""
        SELECT l.species_id, s.id, s.scientific_name, s.common_name_tr, s.common_name_en,
               s.edibility, s.toxicity_level, s.key_diff_tr, s.key_diff_en, s.symptoms_toxin
        FROM lookalikes l
        JOIN species s ON s.id = l.lookalike_species_id
        WHERE l.species_id IN ({ph})
        ORDER BY s.toxicity_level DESC, s.id ASC
        """,
        ids,
    ).fetchall()
    by_sp: dict[int, list[dict]] = {}
    for row in rows:
        by_sp.setdefault(row[0], []).append({
            "id": row[1],
            "scientific_name": row[2],
            "common_name_tr": row[3],
            "common_name_en": row[4],
            "edibility": row[5],
            "toxicity_level": row[6],
            "key_diff_tr": row[7],
            "key_diff_en": row[8],
            "symptoms_toxin": row[9],
        })
    for r in results:
        r["deadly_lookalikes"] = by_sp.get(r["id"], [])


def query_flora(
    conn: sqlite3.Connection,
    q: str = "",
    kingdom: str = "",
    edibility: str = "",
    gill_type: str = "",
    spore_print: str = "",
    ring_volva: str = "",
    odor: str = "",
    limit: int = 20,
) -> dict:
    t0 = time.perf_counter()
    limit = max(1, min(60, int(limit or 20)))
    fts_terms: list[str] = []
    for raw_t in fold_tr(q).split()[:8]:
        c = re.sub(r"[^a-z0-9]", "", raw_t)
        if c:
            fts_terms.append(f'"{c}"*')
    for trait in (gill_type, spore_print, ring_volva, odor):
        tc = fold_tr(trait)
        if tc:
            for part in tc.split():
                fts_terms.append(f'"{part}"*')

    wheres = []
    params: list = []
    if kingdom.strip():
        wheres.append("LOWER(s.kingdom) = ?")
        params.append(kingdom.strip().lower())
    if edibility.strip():
        wheres.append("LOWER(s.edibility) = ?")
        params.append(edibility.strip().lower())

    rows = []
    if fts_terms:
        match_expr = " AND ".join(fts_terms)
        where_sql = " AND ".join(["species_fts MATCH ?", *wheres])
        sql = f"""
            SELECT {SPECIES_COLS} FROM species s
            JOIN species_fts ON species_fts.rowid = s.id
            WHERE {where_sql}
            ORDER BY
                CASE WHEN s.source LIKE '%Core%' THEN 0 ELSE 1 END,
                s.toxicity_level DESC,
                bm25(species_fts, 4.0, 4.0, 3.0, 2.0, 2.5, 2.0, 1.5, 1.0)
            LIMIT ?
        """
        for r in conn.execute(sql, [match_expr, *params, limit]).fetchall():
            rows.append(_row_to_species(r))
    else:
        where_sql = (" WHERE " + " AND ".join(wheres)) if wheres else ""
        sql = f"""
            SELECT {SPECIES_COLS} FROM species s
            {where_sql}
            ORDER BY CASE WHEN s.source LIKE '%Core%' THEN 0 ELSE 1 END, s.toxicity_level DESC, s.id ASC
            LIMIT ?
        """
        for r in conn.execute(sql, [*params, limit]).fetchall():
            rows.append(_row_to_species(r))

    _attach_deadly_lookalikes(conn, rows)
    elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
    return {
        "ok": True,
        "count": len(rows),
        "query_ms": elapsed_ms,
        "mandatory_fungi_warning_tr": MANDATORY_FUNGI_WARNING_TR,
        "mandatory_fungi_warning_en": MANDATORY_FUNGI_WARNING_EN,
        "mandatory_plant_warning_tr": MANDATORY_PLANT_WARNING_TR,
        "mandatory_plant_warning_en": MANDATORY_PLANT_WARNING_EN,
        "poison_protocol_ref": "MedicalVaultSystem",
        "results": rows,
    }


def get_status(db_path: Path) -> dict:
    if not db_path.is_file():
        return {"ok": True, "exists": False, "db_path": str(db_path), "total_count": 0, "size_bytes": 0}
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=10.0)
    try:
        meta = dict(conn.execute("SELECT key, value FROM meta").fetchall())
    except Exception:
        meta = {}
    conn.close()
    return {
        "ok": True,
        "exists": True,
        "db_path": str(db_path),
        "total_count": int(meta.get("total_count") or 0),
        "fungi_count": int(meta.get("fungi_count") or 0),
        "plant_count": int(meta.get("plant_count") or 0),
        "deadly_toxic_count": int(meta.get("deadly_toxic_count") or 0),
        "lookalike_links": int(meta.get("lookalike_links") or 0),
        "sources": meta.get("sources", ""),
        "size_bytes": db_path.stat().st_size,
    }


def serve_stdio(db_path: Path) -> None:
    conn = None
    cached_mtime = -1

    def get_ro() -> sqlite3.Connection:
        nonlocal conn, cached_mtime
        if not db_path.is_file():
            compile_flora_database(db_path, rebuild=False)
        st = db_path.stat()
        mt = getattr(st, "st_mtime_ns", int(st.st_mtime * 1e9))
        if conn is None or mt != cached_mtime:
            if conn is not None:
                try:
                    conn.close()
                except Exception:
                    pass
            conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=15.0)
            cached_mtime = mt
        return conn

    try:
        get_ro()
    except Exception:
        pass

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            op = req.get("op", "search")
            if op == "status":
                get_ro()
                resp = get_status(db_path)
            else:
                c = get_ro()
                resp = query_flora(
                    c,
                    q=str(req.get("q") or ""),
                    kingdom=str(req.get("kingdom") or ""),
                    edibility=str(req.get("edibility") or ""),
                    gill_type=str(req.get("gill_type") or ""),
                    spore_print=str(req.get("spore_print") or ""),
                    ring_volva=str(req.get("ring_volva") or ""),
                    odor=str(req.get("odor") or ""),
                    limit=int(req.get("limit") or 20),
                )
        except Exception as exc:
            resp = {"ok": False, "error": str(exc), "results": []}
        sys.stdout.write(json.dumps(resp, ensure_ascii=False) + "\n")
        sys.stdout.flush()


def run_self_test(tmp_db: Path) -> None:
    if tmp_db.exists():
        tmp_db.unlink()
    info = compile_flora_database(tmp_db, rebuild=True)
    assert info["total"] >= 18, f"Expected curated flora+fungi core, got {info}"
    conn = sqlite3.connect(f"file:{tmp_db}?mode=ro", uri=True)

    # 1. Deadly Lookalike check: Morchella esculenta MUST link Gyromitra esculenta & deadly Gyromitra links first
    m = query_flora(conn, q="kuzugobegi")
    assert m["count"] >= 2
    assert m["results"][0]["scientific_name"] == "Gyromitra esculenta", "Deadly lookalike should surface first!"
    morchella = next(x for x in m["results"] if x["scientific_name"] == "Morchella esculenta")
    twins = [x["scientific_name"] for x in morchella["deadly_lookalikes"]]
    assert "Gyromitra esculenta" in twins, f"Missing Gyromitra twin: {twins}"

    # 2. Allium ursinum MUST link Colchicum autumnale
    a = query_flora(conn, q="yabani sarimsak")
    assert a["count"] >= 1
    allium = next(x for x in a["results"] if x["scientific_name"] == "Allium ursinum")
    assert any(x["scientific_name"] == "Colchicum autumnale" for x in allium["deadly_lookalikes"])

    # 3. Conium maculatum search + Amanita volva trait filter
    c = query_flora(conn, q="baldiran")
    assert c["count"] >= 1 and c["results"][0]["toxicity_level"] == 3
    v = query_flora(conn, kingdom="Fungi", ring_volva="ring volva")
    assert any(x["scientific_name"] == "Amanita phalloides" for x in v["results"])

    conn.close()
    print(json.dumps({"flora_self_test": "OK", "total": info["total"], "size_bytes": info["size_bytes"]}))


def main() -> None:
    ap = argparse.ArgumentParser(description="Siginak Offline Flora & Fungi Builder & Search")
    ap.add_argument("--db", default=str(DEFAULT_DB_PATH))
    ap.add_argument("--danish-zip", default="", help="Path to DanishFungi2024.zip / DF20-metadata.zip")
    ap.add_argument("--nomad-json", default="", help="Path to natural_remedies.json")
    ap.add_argument("--rebuild", action="store_true")
    ap.add_argument("--query", default="")
    ap.add_argument("--kingdom", default="")
    ap.add_argument("--edibility", default="")
    ap.add_argument("--gill-type", default="")
    ap.add_argument("--spore-print", default="")
    ap.add_argument("--ring-volva", default="")
    ap.add_argument("--odor", default="")
    ap.add_argument("--limit", type=int, default=20)
    ap.add_argument("--status", action="store_true")
    ap.add_argument("--serve-stdio", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()

    db_path = Path(args.db)
    if args.self_test:
        tmp = Path(os.environ.get("TMPDIR", "/tmp")) / f"sig_flora_selftest_{os.getpid()}.db"
        try:
            run_self_test(tmp)
        finally:
            try:
                tmp.unlink(missing_ok=True)
            except Exception:
                pass
        return

    if args.serve_stdio:
        serve_stdio(db_path)
        return

    if args.status:
        print(json.dumps(get_status(db_path), ensure_ascii=False))
        return

    if any([args.query, args.kingdom, args.edibility, args.gill_type, args.spore_print, args.ring_volva, args.odor]):
        if not db_path.is_file():
            compile_flora_database(db_path, rebuild=False)
        conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=10.0)
        res = query_flora(
            conn,
            q=args.query,
            kingdom=args.kingdom,
            edibility=args.edibility,
            gill_type=args.gill_type,
            spore_print=args.spore_print,
            ring_volva=args.ring_volva,
            odor=args.odor,
            limit=args.limit,
        )
        conn.close()
        print(json.dumps(res, ensure_ascii=False))
        return

    dz = Path(args.danish_zip) if args.danish_zip else None
    nj = Path(args.nomad_json) if args.nomad_json else None
    print(json.dumps(compile_flora_database(db_path, danish_zip=dz, nomad_json=nj, rebuild=args.rebuild), ensure_ascii=False))


if __name__ == "__main__":
    main()
