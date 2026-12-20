#!/usr/bin/env python3
"""
SIĞINAK PORTAL — Offline Biomedical SQLite FTS5 Builder & Query Engine (PH3-T01).
Zero third-party dependencies (100% Python stdlib: sqlite3 + json + xml + zipfile).
Compiles and queries `04_YAPAY_ZEKA_USB/BioMed_ONNX/pill_catalog.db` completely offline.
"""
import argparse
import json
import os
import re
import sqlite3
import sys
import time
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

for _io in (sys.stdin, sys.stdout, sys.stderr):
    try:
        if hasattr(_io, "reconfigure"):
            _io.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

SCRIPT_DIR = Path(__file__).resolve().parent
BIOMED_DIR = SCRIPT_DIR
DEFAULT_DB_PATH = BIOMED_DIR / "pill_catalog.db"

MANDATORY_DISCLAIMER_TR = (
    "TIBBİ UYARI: Bu bilgiler yalnızca çevrimdışı acil durum referansı amaçlıdır; kesin tıbbi teşhis veya reçete yerine geçmez. "
    "Özellikle dar terapötik indeksli ilaçlar (insülin, digoksin, varfarin/kan sulandırıcılar, opioidler) yanlış kullanımda hayati risk taşır."
)
MANDATORY_DISCLAIMER_EN = (
    "MEDICAL DISCLAIMER: Offline emergency reference only; not a substitute for professional medical diagnosis or prescription. "
    "Verify physical imprint, strength, and expiration before administration."
)

TR_FOLD_MAP = str.maketrans({
    "ı": "i", "İ": "i", "I": "i",
    "ğ": "g", "Ğ": "g",
    "ü": "u", "Ü": "u",
    "ş": "s", "Ş": "s",
    "ö": "o", "Ö": "o",
    "ç": "c", "Ç": "c",
})

COLOR_BILINGUAL = {
    "white": ["white", "beyaz"],
    "beyaz": ["white", "beyaz"],
    "blue": ["blue", "mavi"],
    "mavi": ["blue", "mavi"],
    "red": ["red", "kirmizi"],
    "kirmizi": ["red", "kirmizi"],
    "pink": ["pink", "pembe"],
    "pembe": ["pink", "pembe"],
    "yellow": ["yellow", "sari"],
    "sari": ["yellow", "sari"],
    "green": ["green", "yesil"],
    "yesil": ["green", "yesil"],
    "brown": ["brown", "kahverengi"],
    "kahverengi": ["brown", "kahverengi"],
    "orange": ["orange", "turuncu"],
    "turuncu": ["orange", "turuncu"],
    "purple": ["purple", "mor"],
    "mor": ["purple", "mor"],
    "gray": ["gray", "grey", "gri"],
    "grey": ["gray", "grey", "gri"],
    "gri": ["gray", "grey", "gri"],
    "black": ["black", "siyah"],
    "siyah": ["black", "siyah"],
}

SHAPE_BILINGUAL = {
    "oval": ["oval", "elliptical"],
    "round": ["round", "yuvarlak", "circular"],
    "yuvarlak": ["round", "yuvarlak"],
    "capsule": ["capsule", "kapsul", "oblong", "caplet"],
    "kapsul": ["capsule", "kapsul", "oblong", "caplet"],
    "oblong": ["oblong", "capsule", "dikdortgen", "uzun"],
    "tablet": ["tablet"],
    "triangle": ["triangle", "ucgen"],
    "ucgen": ["triangle", "ucgen"],
    "diamond": ["diamond", "baklava"],
    "square": ["square", "kare"],
    "kare": ["square", "kare"],
}

PHARMA_SYNONYM_GROUPS = [
    ["paracetamol", "parasetamol", "acetaminophen", "asetaminofen", "apap"],
    ["digoxin", "digoksin"],
    ["warfarin", "varfarin", "coumadin"],
    ["amoxicillin", "amoksisilin"],
    ["clavulanic", "klavulanik", "klavulanat"],
    ["hydrocodone", "hidrokodon"],
    ["oxycodone", "oksikodon"],
    ["morphine", "morfin"],
    ["codeine", "kodein"],
    ["acetylsalicylic", "asetilsalisilik", "aspirin", "coraspin"],
    ["ciprofloxacin", "siprofloksasin", "cipro"],
    ["azithromycin", "azitromisin", "azitro"],
    ["gliclazide", "gliklazid"],
    ["glimepiride", "glimepirid"],
    ["levothyroxine", "levotiroksin"],
    ["esomeprazole", "esomeprazol"],
    ["metoclopramide", "metoklopramid"],
    ["fentanyl", "fentanil"],
    ["naloxone", "nalokson"],
    ["enoxaparin", "enoksaparin"],
]

PHARMA_SYNONYM_MAP = {}
for _grp in PHARMA_SYNONYM_GROUPS:
    for _tok in _grp:
        PHARMA_SYNONYM_MAP[_tok] = _grp


def fold_tr(text: str) -> str:
    if not text:
        return ""
    s = text.translate(TR_FOLD_MAP).lower()
    s = re.sub(r"[^a-z0-9]+", " ", s).strip()
    return s


def compact_code(text: str) -> str:
    if not text:
        return ""
    return re.sub(r"[^a-z0-9]", "", text.translate(TR_FOLD_MAP).lower())


def normalize_imprint_variants(imprint: str) -> str:
    if not imprint:
        return ""
    parts = [p.strip() for p in re.split(r"[;,/\s]+", imprint) if p.strip()]
    joined = "".join(parts)
    spaced = " ".join(parts)
    folded = fold_tr(spaced)
    comp = compact_code(joined)
    tokens = {folded, comp}
    if parts:
        tokens.add(" ".join(compact_code(p) for p in parts if p))
    return " ".join(sorted(t for t in tokens if t))


def classify_high_risk(
    name: str,
    active_ingredient: str,
    dea_schedule: str = "",
    warnings_text: str = "",
) -> tuple[str, str, str]:
    hay = fold_tr(f"{name} {active_ingredient} {dea_schedule} {warnings_text}")
    dea = (dea_schedule or "").strip().upper()

    if any(k in hay for k in ("digoxin", "digoksin", "digitoxin", "lanoxin")):
        return (
            "cardiac_glycoside",
            "KRİTİK RİSK (KALP GLİKOZİDİ): Çok dar terapötik aralık! Doz aşımı bradikardi, ölümcül aritmi ve sarı-yeşil görme bozukluğu yapar.",
            "CRITICAL HIGH-RISK (CARDIAC GLYCOSIDE): Narrow therapeutic index. Overdose causes fatal arrhythmia and heart block.",
        )

    if any(k in hay for k in (
        "insulin", "lantus", "humalog", "novorapid", "levemir", "apidra", "tresiba", "toujeo",
        "glimepirid", "glimepiride", "gliklazid", "gliclazide", "glipizid", "glipizide",
        "glibenklamid", "glyburide", "diamicron", "amaryl", "betanorm",
    )):
        return (
            "insulin_hypoglycemic",
            "KRİTİK RİSK (HİPOGLİSEMİ): İnsülin veya sülfonilüre ağır hipoglisemi, nöbet ve komaya yol açabilir. Öğün ve kan şekeri takibi şarttır.",
            "CRITICAL HIGH-RISK (HYPOGLYCEMIC): Can induce severe fatal hypoglycemia. Monitor blood glucose and carbohydrate intake.",
        )

    if any(k in hay for k in (
        "warfarin", "varfarin", "coumadin", "rivaroxaban", "xarelto", "apixaban", "eliquis",
        "dabigatran", "pradaxa", "enoxaparin", "enoksaparin", "clexane", "oksapar", "heparin",
        "edoxaban", "clopidogrel", "klopidogrel", "plavix",
    )):
        return (
            "anticoagulant",
            "KRİTİK RİSK (ANTİKOAGÜLAN / KAN SULANDIRICI): İç kanama ve durdurulamayan hemoraji riski. Travma ve NSAİİ/aspirin ile kombinasyondan kaçının.",
            "CRITICAL HIGH-RISK (ANTICOAGULANT): Severe bleeding hazard. Avoid concurrent NSAIDs/aspirin and monitor for hemorrhage.",
        )

    if dea in ("CI", "CII", "CIII", "CIV") or any(k in hay for k in (
        "hydrocodone", "hidrokodon", "oxycodone", "oksikodon", "morphine", "morfin",
        "fentanyl", "fentanil", "hydromorphone", "methadone", "metadon",
        "buprenorphine", "buprenorfin", "codeine", "kodein", "tramadol", "contramal",
        "meperidine", "pethidine", "dolantin", "aldolan", "remifentanil",
    )):
        return (
            "opioid_controlled",
            "KRİTİK RİSK (OPİOİD / KONTROLLÜ MADDE): Solunum depresyonu, bilinç kaybı ve bağımlılık riski! Alkol/sedatiflerle ASLA birleştirmeyin; aşırı dozda nalokson gerekir.",
            "CRITICAL HIGH-RISK (OPIOID / CONTROLLED): Life-threatening respiratory depression and overdose risk. Never combine with alcohol/benzodiazepines.",
        )

    if any(k in hay for k in ("paracetamol", "parasetamol", "acetaminophen", "asetaminofen", "parol", "calpol", "tylenol", "vermidon", "tylol")):
        return (
            "paracetamol_hepatotoxicity",
            "DOZ UYARISI (PARASETAMOL): Yetişkinlerde 24 saatte 4 gram (8x500mg) üzerine çıkılması akut karaciğer yetmezliğine yol açar; alkol ve diğer parasetamol içeren ilaçlarla toplam dozu sayın.",
            "DOSE WARNING (ACETAMINOPHEN): Exceeding 4 g/24h risks acute hepatic necrosis. Check total combined dose across all cold/pain products.",
        )

    if any(k in hay for k in ("amoxicillin", "amoksisilin", "penicillin", "penisilin", "ampicillin", "augmentin", "klamoks", "amoklavin", "ceftriaxone", "seftriakson")):
        return (
            "beta_lactam_allergy",
            "ALERJİ UYARISI (BETA-LAKTAM): Penisilin veya sefalosporin alerjisi olanlarda anafilaktik şok yapabilir! Uygulamadan önce mutlaka alerji öyküsü sorgulanmalıdır.",
            "ALLERGY WARNING (BETA-LACTAM): Anaphylaxis risk in penicillin-allergic patients. Verify allergy history before administration.",
        )

    return ("", "", "")


TR_INGREDIENT_HINTS = [
    (re.compile(r"\bPAROL\b|\bVERMIDON\b|\bCALPOL\b|\bTYLOL\b|\bMINOSET\b|\bTAMOL\b", re.I), "Paracetamol (Acetaminophen)", "TABLET", "White", "Oval"),
    (re.compile(r"\bAUGMENTIN\b|\bKLAMOKS\b|\bAMOKLAVIN\b|\bBIOMENT\b|\bCROXILEX\b", re.I), "Amoxicillin / Clavulanic Acid", "FILM TABLET", "White", "Oval"),
    (re.compile(r"\bCOUMADIN\b", re.I), "Warfarin Sodium", "TABLET", "Pink", "Round"),
    (re.compile(r"\bCORASPIN\b|\bECOPIRIN\b|\bASPIRIN\b", re.I), "Acetylsalicylic Acid", "TABLET", "White", "Round"),
    (re.compile(r"\bMAJEZIK\b", re.I), "Flurbiprofen", "FILM TABLET", "Blue", "Oval"),
    (re.compile(r"\bARVELES\b|\bDEXDAY\b", re.I), "Dexketoprofen Trometamol", "FILM TABLET", "White", "Round"),
    (re.compile(r"\bDIGOXIN\b|\bDIGOKSIN\b", re.I), "Digoxin", "TABLET", "White", "Round"),
    (re.compile(r"\bLANTUS\b|\bHUMALOG\b|\bNOVORAPID\b|\bLEVEMIR\b|\bINSULIN\b", re.I), "Insulin", "INJECTION", "", ""),
    (re.compile(r"\bDIAMICRON\b|\bBETANORM\b", re.I), "Gliclazide", "TABLET", "White", "Oblong"),
    (re.compile(r"\bAMARYL\b", re.I), "Glimepiride", "TABLET", "", ""),
    (re.compile(r"\bGLUCOPHAGE\b|\bDIAFORMIN\b|\bMATOFIN\b", re.I), "Metformin Hydrochloride", "FILM TABLET", "White", "Oblong"),
    (re.compile(r"\bCONTRAMAL\b|\bTRAMADOL\b", re.I), "Tramadol Hydrochloride", "CAPSULE", "Yellow/Green", "Capsule"),
    (re.compile(r"\bMORFIN\b", re.I), "Morphine Sulfate", "AMPULE / TABLET", "", ""),
    (re.compile(r"\bXARELTO\b", re.I), "Rivaroxaban", "FILM TABLET", "Red", "Round"),
    (re.compile(r"\bELIQUIS\b", re.I), "Apixaban", "FILM TABLET", "Pink", "Oval"),
    (re.compile(r"\bVENTOLIN\b", re.I), "Salbutamol", "INHALER", "", ""),
    (re.compile(r"\bCIPRO\b|\bCIPRASID\b", re.I), "Ciprofloxacin", "FILM TABLET", "White", "Oblong"),
    (re.compile(r"\bAZITRO\b|\bZITROMAX\b", re.I), "Azithromycin", "FILM TABLET", "White", "Oval"),
    (re.compile(r"\bNEXIUM\b", re.I), "Esomeprazole", "TABLET", "Pink", "Oblong"),
    (re.compile(r"\bMETPAMID\b", re.I), "Metoclopramide", "TABLET", "White", "Round"),
    (re.compile(r"\bEUTHYROX\b|\bLEVOTIRON\b", re.I), "Levothyroxine Sodium", "TABLET", "White", "Round"),
    (re.compile(r"\bNUROFEN\b|\bBRUFEN\b|\bDOLVEN\b|\bIBUFEN\b", re.I), "Ibuprofen", "TABLET", "White", "Round"),
    (re.compile(r"\bDELIX\b", re.I), "Ramipril", "TABLET", "", "Oblong"),
    (re.compile(r"\bBELOC\b", re.I), "Metoprolol Succinate", "TABLET", "White", "Round"),
]


def infer_tr_metadata(name: str) -> tuple[str, str, str, str, str]:
    strength_m = re.search(r"(\d+(?:[.,]\d+)?\s*(?:MG|MCG|G|ML|IU|U/ML)(?:/\d+(?:[.,]\d+)?\s*(?:MG|ML))?)", name, re.I)
    strength = strength_m.group(1).upper() if strength_m else ""
    for pat, active, form, color, shape in TR_INGREDIENT_HINTS:
        if pat.search(name):
            return active, strength, form, color, shape
    form = ""
    u = name.upper()
    for token in ("FILM TABLET", "TABLET", "KAPSÜL", "KAPSUL", "ŞURUP", "SURUP", "AMPUL", "FLAKON", "KREM", "MERHEM", "DAMLA", "SPREY"):
        if token in u:
            form = token
            break
    return "", strength, form, "", ""


CURATED_SEED_PILLS = [
    {
        "country": "TR",
        "gtin": "08699514010012",
        "ndc": "",
        "name": "PAROL 500 MG 20 TABLET (ATABAY)",
        "active_ingredient": "Paracetamol (Acetaminophen)",
        "strength": "500 mg",
        "dosage_form": "Tablet",
        "shape": "Oval / Oblong",
        "color": "Beyaz / White",
        "imprint": "PAROL",
        "score": "1 (Çentikli)",
        "size_mm": 17.0,
        "warnings_tr": "Ağrı kesici ve ateş düşürücü. Yetişkinde maksimum günlük doz 4000 mg (8 tablet). Karaciğer hastalığı veya kronik alkol kullanımında hepatotoksisite riski yüksektir.",
        "warnings_en": "Analgesic/antipyretic. Max adult dose 4000 mg/24h (8 tablets). Severe hepatotoxicity risk in liver disease or overdose.",
        "contraindications": "Ağır hepatoselüler yetmezlik, parasetamol aşırı duyarlılığı.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699514010029",
        "ndc": "",
        "name": "PAROL 500 MG 30 TABLET (ATABAY)",
        "active_ingredient": "Paracetamol (Acetaminophen)",
        "strength": "500 mg",
        "dosage_form": "Tablet",
        "shape": "Oval / Oblong",
        "color": "Beyaz / White",
        "imprint": "PAROL",
        "score": "1 (Çentikli)",
        "size_mm": 17.0,
        "warnings_tr": "Ağrı kesici ve ateş düşürücü. Günlük toplam parasetamol dozu 4 g'ı aşmamalıdır.",
        "warnings_en": "Analgesic/antipyretic. Do not exceed 4 g total acetaminophen per 24 hours.",
        "contraindications": "Ağır karaciğer yetmezliği.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699522092341",
        "ndc": "",
        "name": "AUGMENTIN BID 1000 MG 10 FILM TABLET (GSK)",
        "active_ingredient": "Amoxicillin Trihydrate 875 mg + Clavulanic Acid 125 mg",
        "strength": "875 mg / 125 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oval",
        "color": "Beyaz / White",
        "imprint": "AC;AUGMENTIN",
        "score": "1 (Çentikli)",
        "size_mm": 21.5,
        "warnings_tr": "Geniş spektrumlu beta-laktam antibiyotik. Penisilin alerjisinde ölümcül anafilaksi riski! Genellikle 12 saatte 1 tok karnına alınır.",
        "warnings_en": "Broad-spectrum penicillin + beta-lactamase inhibitor. Contraindicated in penicillin allergy; risk of anaphylaxis and Clostridioides difficile diarrhea.",
        "contraindications": "Penisilin/sefalosporin aşırı duyarlılığı, amoksisilin-klavulanat ilişkili kolestatik sarılık öyküsü.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699522092358",
        "ndc": "",
        "name": "AUGMENTIN BID 1000 MG 14 FILM TABLET (GSK)",
        "active_ingredient": "Amoxicillin Trihydrate 875 mg + Clavulanic Acid 125 mg",
        "strength": "875 mg / 125 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oval",
        "color": "Beyaz / White",
        "imprint": "AC",
        "score": "1 (Çentikli)",
        "size_mm": 21.5,
        "warnings_tr": "Beta-laktam antibiyotik. Penisilin alerjisi sorgulanmalıdır.",
        "warnings_en": "Broad-spectrum antibiotic. Verify absence of penicillin allergy.",
        "contraindications": "Penisilin aşırı duyarlılığı.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "US",
        "gtin": "00304060123015",
        "ndc": "0406-0123",
        "name": "HYDROCODONE BITARTRATE AND ACETAMINOPHEN 5 MG / 325 MG (SPECGX / MALLINCKRODT)",
        "active_ingredient": "Hydrocodone Bitartrate 5 mg + Acetaminophen 325 mg",
        "strength": "5 mg / 325 mg",
        "dosage_form": "Tablet",
        "shape": "Capsule / Oblong",
        "color": "White / Beyaz",
        "imprint": "M367",
        "score": "1 (Scored)",
        "size_mm": 16.0,
        "dea_schedule": "CII",
        "warnings_tr": "KARA KUTU UYARISI (OPİOİD + PARASETAMOL): Hayatı tehdit eden solunum depresyonu, bağımlılık ve parasetamol kaynaklı akut karaciğer yetmezliği riski. Alkol veya benzodiazepinlerle ASLA kullanmayın.",
        "warnings_en": "BOXED WARNING (Schedule II Opioid + Acetaminophen): Addiction, life-threatening respiratory depression, accidental fatal ingestion, neonatal withdrawal, and acute hepatic necrosis above 4g/day acetaminophen.",
        "contraindications": "Significant respiratory depression, acute/severe bronchial asthma, gastrointestinal obstruction (paralytic ileus), hypersensitivity.",
        "source": "NIH Pillbox / OpenFDA",
    },
    {
        "country": "US",
        "gtin": "00304060124012",
        "ndc": "0406-0124",
        "name": "HYDROCODONE BITARTRATE AND ACETAMINOPHEN 7.5 MG / 325 MG",
        "active_ingredient": "Hydrocodone Bitartrate 7.5 mg + Acetaminophen 325 mg",
        "strength": "7.5 mg / 325 mg",
        "dosage_form": "Tablet",
        "shape": "Capsule / Oblong",
        "color": "White / Beyaz",
        "imprint": "M366",
        "score": "1 (Scored)",
        "size_mm": 16.0,
        "dea_schedule": "CII",
        "warnings_tr": "OPİOİD ANALJEZİK: Solunum baskılanması riski; yalnızca tıbbi gözetimde.",
        "warnings_en": "Schedule II Opioid. Risk of fatal respiratory depression.",
        "contraindications": "Respiratory depression, ileus.",
        "source": "NIH Pillbox / OpenFDA",
    },
    {
        "country": "TR",
        "gtin": "08699546010035",
        "ndc": "",
        "name": "COUMADIN 5 MG 28 TABLET (WARFARIN)",
        "active_ingredient": "Warfarin Sodium",
        "strength": "5 mg",
        "dosage_form": "Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Pembe / Pink",
        "imprint": "COUMADIN;5",
        "score": "1 (Çentikli)",
        "size_mm": 8.0,
        "warnings_tr": "K VİTAMİNİ ANTAGONİSTİ ANTİKOAGÜLAN: Majör ve ölümcül iç kanama riski! INR takibi olmadan doz değiştirilmez; aspirin, NSAİİ ve bazı antibiyotiklerle ciddi etkileşime girer.",
        "warnings_en": "Vitamin K antagonist anticoagulant. Major fatal bleeding hazard; narrow INR therapeutic window.",
        "contraindications": "Aktif kanama, gebelik, şiddetli kontrolsüz hipertansiyon, yakın dönem kafa/omurga cerrahisi.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699516010010",
        "ndc": "",
        "name": "DIGOXIN-SANDOZ 0.25 MG 50 TABLET",
        "active_ingredient": "Digoxin",
        "strength": "0.25 mg",
        "dosage_form": "Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Beyaz / White",
        "imprint": "DIGOXIN;0.25",
        "score": "1 (Çentikli)",
        "size_mm": 7.0,
        "warnings_tr": "KALP GLİKOZİDİ: Son derece dar güvenli doz aralığı. Bulantı, kusma, nabız düşüklüğü (<50/dk) ve sarı-yeşil hale görme zehirlenme belirtisidir.",
        "warnings_en": "Cardiac glycoside with narrow therapeutic margin. Toxicity presents with nausea, bradycardia, arrhythmias, and xanthopsia.",
        "contraindications": "Ventriküler fibrilasyon, 2./3. derece AV blok, dijital toksisitesi.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699809950018",
        "ndc": "",
        "name": "LANTUS SOLOSTAR 100 U/ML ENJEKSIYONLUK COZELTI (INSULIN GLARGINE)",
        "active_ingredient": "Insulin Glargine",
        "strength": "100 U/mL",
        "dosage_form": "Kullanıma Hazır Kalem",
        "shape": "Pen / Kalem",
        "color": "Şeffaf / Clear",
        "imprint": "LANTUS",
        "score": "",
        "size_mm": 0.0,
        "warnings_tr": "UZUN ETKİLİ BAZAL İNSÜLİN: Yalnış ünite hesabı ölümcül hipoglisemi koması yapar! Damar içine (IV) verilmez; yalnızca deri altı (SC). Soğuk zincir (+2..+8°C) korunmalıdır, dondurulmaz.",
        "warnings_en": "Long-acting basal insulin. Incorrect dosing causes severe fatal hypoglycemia. Subcutaneous only; keep refrigerated (never freeze).",
        "contraindications": "Hipoglisemi atağı sırasında kontrendikedir.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699510010042",
        "ndc": "",
        "name": "DIAMICRON MR 60 MG 30 MODIFIYE SALIMLI TABLET",
        "active_ingredient": "Gliclazide",
        "strength": "60 mg",
        "dosage_form": "Modifiye Salımlı Tablet",
        "shape": "Oblong / Uzun",
        "color": "Beyaz / White",
        "imprint": "DIA;60",
        "score": "1 (Çentikli)",
        "size_mm": 15.0,
        "warnings_tr": "SÜLFONİLÜRE ORAL ANTİDİYABETİK: Öğün atlandığında uzun süreli ağır hipoglisemi gelişebilir. Kahvaltı ile alınır.",
        "warnings_en": "Sulfonylurea oral hypoglycemic. Risk of prolonged severe hypoglycemia especially in elderly or fasting states.",
        "contraindications": "Tip 1 diyabet, diyabetik ketoasidoz, ağır böbrek/karaciğer yetmezliği.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699546010011",
        "ndc": "",
        "name": "CORASPIN 100 MG 30 ENTERIK KAPLI TABLET (BAYER)",
        "active_ingredient": "Acetylsalicylic Acid",
        "strength": "100 mg",
        "dosage_form": "Enterik Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Beyaz / White",
        "imprint": "BAYER",
        "score": "0",
        "size_mm": 7.0,
        "warnings_tr": "ANTİTROMBOSİTİK / KAN SULANDIRICI: Aktif mide ülseri veya kafa içi kanama şüphesinde verilmez. Akut koroner sendrom şüphesinde çiğnenerek acil kullanımı vardır; çocuklarda Reye sendromu riski nedeniyle kullanılmaz.",
        "warnings_en": "Antiplatelet NSAID. GI hemorrhage hazard; avoid in children/teens with viral illness (Reye syndrome).",
        "contraindications": "Aktif peptik ülser, hemoraji eğilimi, salisilat alerjisi, gebelik 3. trimester.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699510030057",
        "ndc": "",
        "name": "CONTRAMAL 50 MG 20 KAPSUL (TRAMADOL)",
        "active_ingredient": "Tramadol Hydrochloride",
        "strength": "50 mg",
        "dosage_form": "Kapsül",
        "shape": "Capsule / Kapsül",
        "color": "Sarı / Yeşil (Yellow/Green)",
        "imprint": "T50;GRUNENTHAL",
        "score": "0",
        "size_mm": 14.0,
        "dea_schedule": "CIV",
        "warnings_tr": "SANTRAL ETKİLİ OPİOİD ANALJEZİK: Nöbet eşiğini düşürür; solunum depresyonu ve serotonin sendromu riski taşır.",
        "warnings_en": "Opioid analgesic with SNRI activity. Lowers seizure threshold; respiratory depression and serotonin syndrome risk.",
        "contraindications": "Akut alkol/hipnotik/opioid zehirlenmesi, kontrolsüz epilepsi, MAO inhibitörü kullanımı.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699502090123",
        "ndc": "",
        "name": "MAJEZIK 100 MG 15 FILM TABLET (SANOVEL)",
        "active_ingredient": "Flurbiprofen",
        "strength": "100 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oval",
        "color": "Mavi / Blue",
        "imprint": "MAJEZIK",
        "score": "1",
        "size_mm": 13.0,
        "warnings_tr": "NSAİİ: Mide-bağırsak kanaması, böbrek yetmezliği ve kardiyovasküler olay riski. Tok karnına alınmalıdır.",
        "warnings_en": "NSAID anti-inflammatory. GI ulcer/bleeding and renal impairment risk.",
        "contraindications": "Aktif GI kanama, ağır kalp/böbrek/karaciğer yetmezliği, NSAİİ astımı.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699717090019",
        "ndc": "",
        "name": "ARVELES 25 MG 20 FILM TABLET",
        "active_ingredient": "Dexketoprofen Trometamol",
        "strength": "25 mg",
        "dosage_form": "Film Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Beyaz / White",
        "imprint": "ARVELES",
        "score": "1",
        "size_mm": 9.0,
        "warnings_tr": "Hızlı etkili NSAİİ ağrı kesici. Mide ülseri ve dehidratasyonda böbrek hasarı riskini artırır.",
        "warnings_en": "Rapid-acting NSAID analgesic. Avoid in dehydration, peptic ulcer, or renal disease.",
        "contraindications": "Aktif peptik ülser, ağır böbrek/kalp yetmezliği.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699522520011",
        "ndc": "",
        "name": "VENTOLIN 100 MCG INHALER 200 DOZ (GSK)",
        "active_ingredient": "Salbutamol (Albuterol)",
        "strength": "100 mcg / puff",
        "dosage_form": "İnhaler",
        "shape": "Inhaler",
        "color": "Mavi / Blue",
        "imprint": "VENTOLIN",
        "score": "",
        "size_mm": 0.0,
        "warnings_tr": "KISA ETKİLİ BRONKODİLATÖR (ACİL KURTARICI): Astım atağı, bronkospazm ve duman inhalasyonunda hava yolunu açar. Taşikardi ve tremor yapabilir.",
        "warnings_en": "Short-acting beta-2 agonist rescue inhaler for acute bronchospasm/asthma. May induce tachycardia.",
        "contraindications": "Salbutamole aşırı duyarlılık.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699508090014",
        "ndc": "",
        "name": "CIPRO 500 MG 14 FILM TABLET (BIOFARMA)",
        "active_ingredient": "Ciprofloxacin",
        "strength": "500 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oblong / Uzun",
        "color": "Beyaz / White",
        "imprint": "CIPRO;500",
        "score": "1",
        "size_mm": 18.0,
        "warnings_tr": "FLOROKİNOLON ANTİBİYOTİK: Tendon kopması (Aşil tendiniti), periferik nöropati ve QT uzaması riski. Gebelikte ve çocuklarda zorunlu olmadıkça kullanılmaz.",
        "warnings_en": "Fluoroquinolone antibiotic. Black box warning for tendinitis/tendon rupture and peripheral neuropathy.",
        "contraindications": "Kinolon aşırı duyarlılığı, eş zamanlı tizanidin kullanımı.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699525090035",
        "ndc": "",
        "name": "AZITRO 500 MG 3 FILM TABLET (DEVA)",
        "active_ingredient": "Azithromycin",
        "strength": "500 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oval",
        "color": "Beyaz / White",
        "imprint": "AZITRO;500",
        "score": "1",
        "size_mm": 17.0,
        "warnings_tr": "MAKROLİD ANTİBİYOTİK: QT aralığı uzaması / aritmi riski; kolestatik sarılık öyküsünde kullanılmaz.",
        "warnings_en": "Macrolide antibiotic. Caution with QT prolongation and hepatic dysfunction.",
        "contraindications": "Makrolid alerjisi, daha önce azitromisin kaynaklı kolestatik sarılık.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699516090128",
        "ndc": "",
        "name": "DIAFORMIN 1000 MG 100 FILM TABLET (METFORMIN)",
        "active_ingredient": "Metformin Hydrochloride",
        "strength": "1000 mg",
        "dosage_form": "Film Tablet",
        "shape": "Oblong / Uzun",
        "color": "Beyaz / White",
        "imprint": "DIAFORMIN;1000",
        "score": "1",
        "size_mm": 19.0,
        "warnings_tr": "BİGUANİD ANTİDİYABETİK: Ağır dehidratasyon, şok veya böbrek yetmezliğinde nadir ama ölümcül laktik asidoz riski!",
        "warnings_en": "Biguanide antihyperglycemic. Contraindicated in severe renal impairment or hypoxemia due to lactic acidosis risk.",
        "contraindications": "eGFR < 30 mL/dk, akut metabolik asidoz, sepsis/şok.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699786090020",
        "ndc": "",
        "name": "XARELTO 20 MG 28 FILM KAPLI TABLET (BAYER)",
        "active_ingredient": "Rivaroxaban",
        "strength": "20 mg",
        "dosage_form": "Film Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Kahverengi-Kırmızı / Brown-Red",
        "imprint": "20;TRIANGLE",
        "score": "0",
        "size_mm": 6.0,
        "warnings_tr": "DOĞRUDAN FAKTÖR Xa ANTİKOAGÜLAN: Kanama riski; ani kesilmesi inme/emboli riskini artırır.",
        "warnings_en": "Factor Xa anticoagulant. Hemorrhage risk; premature discontinuation increases thrombotic events.",
        "contraindications": "Klinik açıdan anlamlı aktif kanama.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699514240013",
        "ndc": "",
        "name": "GE-ORAL 27.9 G 2 SASE (ORAL REHIDRATASYON TUZU)",
        "active_ingredient": "Sodium Chloride + Potassium Chloride + Sodium Citrate + Glucose",
        "strength": "27.9 g/L",
        "dosage_form": "Oral Toz Saşe",
        "shape": "Powder / Toz",
        "color": "Beyaz / White",
        "imprint": "GE-ORAL",
        "score": "",
        "size_mm": 0.0,
        "warnings_tr": "DSÖ FORMÜLÜ ORAL REHİDRATASYON SIVISI (ORS): 1 litre temiz/kaynatılmış soğutulmuş suya 1 saşe tam karıştırılır. Yoğun hazırlanması hipernatremi yapar!",
        "warnings_en": "WHO Oral Rehydration Salts (ORS). Dissolve 1 sachet in exact 1 liter of safe water. Over-concentrated mixing risks hypernatremia.",
        "contraindications": "İntestinal obstrüksiyon, şok/bilinç kaybı (aspirasyon riski).",
        "source": "TİTCK / Seed",
    },
    {
        "country": "US",
        "gtin": "00300710155235",
        "ndc": "0071-0155",
        "name": "LIPITOR 10 MG FILM-COATED TABLETS",
        "active_ingredient": "Atorvastatin Calcium",
        "strength": "10 mg",
        "dosage_form": "Tablet",
        "shape": "Oval",
        "color": "White / Beyaz",
        "imprint": "PD;155;10",
        "score": "0",
        "size_mm": 10.0,
        "warnings_tr": "STATİN (LİPİD DÜŞÜRÜCÜ): Açıklanamayan kas ağrısı/rabdomiyoliz ve karaciğer enzim artışı uyarı bulgusudur.",
        "warnings_en": "HMG-CoA reductase inhibitor. Monitor for myopathy/rhabdomyolysis and elevated hepatic transaminases.",
        "contraindications": "Aktif karaciğer hastalığı, gebelik, emzirme.",
        "source": "NIH Pillbox / OpenFDA",
    },
    {
        "country": "US",
        "gtin": "00304091215014",
        "ndc": "0409-1215",
        "name": "NALOXONE HYDROCHLORIDE INJECTION 0.4 MG/ML",
        "active_ingredient": "Naloxone Hydrochloride",
        "strength": "0.4 mg/mL",
        "dosage_form": "Injection",
        "shape": "Ampule / Vial",
        "color": "Clear",
        "imprint": "NALOXONE",
        "score": "",
        "size_mm": 0.0,
        "warnings_tr": "ACİL OPİOİD ANTİDOTU: Opioid aşırı dozunda (solunum durması, topluiğne başı pupilla) hayat kurtarıcıdır. Yarı ömrü (30-90 dk) bazı opioidlerden kısa olduğu için tekrar solunum durması açısından hasta izlenmelidir.",
        "warnings_en": "Emergency opioid antagonist. Reverses opioid-induced respiratory depression; duration may be shorter than long-acting opioids requiring repeat doses.",
        "contraindications": "Naloksona bilinen aşırı duyarlılık.",
        "source": "OpenFDA / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699510010097",
        "ndc": "",
        "name": "EUTHYROX 100 MCG 50 TABLET (MERCK)",
        "active_ingredient": "Levothyroxine Sodium",
        "strength": "100 mcg",
        "dosage_form": "Tablet",
        "shape": "Round / Yuvarlak",
        "color": "Beyaz / White",
        "imprint": "EM;100",
        "score": "1 (Çentikli)",
        "size_mm": 7.0,
        "warnings_tr": "TİROİD HORMONU: Sabah aç karnına suyla alınır; demir/kalsiyum/antiasitlerden en az 4 saat ayrı tutulur.",
        "warnings_en": "Thyroid hormone replacement. Take on empty stomach; separate from iron/calcium/antacids by 4 hours.",
        "contraindications": "Tedavi edilmemiş tirotoksikoz, akut miyokard enfarktüsü, tedavi edilmemiş adrenal yetmezlik.",
        "source": "TİTCK / Seed",
    },
    {
        "country": "TR",
        "gtin": "08699586010016",
        "ndc": "",
        "name": "NEXIUM 40 MG 28 ENTERIK KAPLI TABLET (ASTRAZENECA)",
        "active_ingredient": "Esomeprazole Magnesium",
        "strength": "40 mg",
        "dosage_form": "Enterik Tablet",
        "shape": "Oblong / Uzun",
        "color": "Pembe / Pink",
        "imprint": "A;EI;40",
        "score": "0",
        "size_mm": 16.0,
        "warnings_tr": "PROTON POMPA İNHİBİTÖRÜ (PPI): Klopidogrel etkisini azaltabilir; çiğnenmeden veya ezilmeden yutulur.",
        "warnings_en": "Proton pump inhibitor. Do not crush/chew enteric tablets.",
        "contraindications": "Esomeprazol veya benzimidazol aşırı duyarlılığı.",
        "source": "TİTCK / Seed",
    },
]


def ensure_pill_schema(conn: sqlite3.Connection) -> None:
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
        CREATE TABLE IF NOT EXISTS pills (
            id INTEGER PRIMARY KEY,
            country TEXT NOT NULL DEFAULT 'US',
            gtin TEXT NOT NULL DEFAULT '',
            ndc TEXT NOT NULL DEFAULT '',
            name TEXT NOT NULL,
            active_ingredient TEXT NOT NULL DEFAULT '',
            strength TEXT NOT NULL DEFAULT '',
            dosage_form TEXT NOT NULL DEFAULT '',
            shape TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT '',
            imprint TEXT NOT NULL DEFAULT '',
            score TEXT NOT NULL DEFAULT '',
            size_mm REAL,
            warnings_tr TEXT NOT NULL DEFAULT '',
            warnings_en TEXT NOT NULL DEFAULT '',
            contraindications TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT '',
            high_risk_class TEXT NOT NULL DEFAULT '',
            dea_schedule TEXT NOT NULL DEFAULT '',
            image_ref TEXT NOT NULL DEFAULT '',
            search_norm TEXT NOT NULL DEFAULT ''
        )
        """
    )
    conn.execute(
        """
        CREATE VIRTUAL TABLE IF NOT EXISTS pills_fts USING fts5(
            name,
            active_ingredient,
            imprint,
            shape,
            color,
            gtin,
            search_norm,
            content='pills',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        )
        """
    )
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS pill_vectors (
            pill_id INTEGER PRIMARY KEY,
            side TEXT NOT NULL DEFAULT 'front',
            vec BLOB NOT NULL
        )
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS pills_ai AFTER INSERT ON pills BEGIN
            INSERT INTO pills_fts(rowid, name, active_ingredient, imprint, shape, color, gtin, search_norm)
            VALUES (new.id, new.name, new.active_ingredient, new.imprint, new.shape, new.color, new.gtin, new.search_norm);
        END
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS pills_ad AFTER DELETE ON pills BEGIN
            INSERT INTO pills_fts(pills_fts, rowid, name, active_ingredient, imprint, shape, color, gtin, search_norm)
            VALUES ('delete', old.id, old.name, old.active_ingredient, old.imprint, old.shape, old.color, old.gtin, old.search_norm);
        END
        """
    )
    conn.execute(
        """
        CREATE TRIGGER IF NOT EXISTS pills_au AFTER UPDATE ON pills BEGIN
            INSERT INTO pills_fts(pills_fts, rowid, name, active_ingredient, imprint, shape, color, gtin, search_norm)
            VALUES ('delete', old.id, old.name, old.active_ingredient, old.imprint, old.shape, old.color, old.gtin, old.search_norm);
            INSERT INTO pills_fts(rowid, name, active_ingredient, imprint, shape, color, gtin, search_norm)
            VALUES (new.id, new.name, new.active_ingredient, new.imprint, new.shape, new.color, new.gtin, new.search_norm);
        END
        """
    )
    conn.execute("CREATE INDEX IF NOT EXISTS idx_pills_gtin ON pills(gtin)")
    conn.execute("CREATE INDEX IF NOT EXISTS idx_pills_ndc ON pills(ndc)")
    conn.execute("CREATE INDEX IF NOT EXISTS idx_pills_imprint ON pills(imprint)")
    conn.execute("CREATE INDEX IF NOT EXISTS idx_pills_country ON pills(country)")


def build_search_norm(row: dict) -> str:
    gtin = str(row.get("gtin") or "")
    ndc = str(row.get("ndc") or "")
    gtin_short = gtin.lstrip("0")
    ndc_comp = compact_code(ndc)
    imprint_vars = normalize_imprint_variants(str(row.get("imprint") or ""))
    fields = [
        fold_tr(str(row.get("name") or "")),
        fold_tr(str(row.get("active_ingredient") or "")),
        fold_tr(str(row.get("shape") or "")),
        fold_tr(str(row.get("color") or "")),
        fold_tr(str(row.get("dosage_form") or "")),
        fold_tr(str(row.get("warnings_tr") or "")[:240]),
        fold_tr(str(row.get("warnings_en") or "")[:200]),
        imprint_vars,
        gtin,
        gtin_short,
        ndc,
        ndc_comp,
    ]
    return " ".join(x for x in fields if x)


def prepare_pill_tuple(row: dict) -> tuple:
    name = str(row.get("name") or "").strip()
    active = str(row.get("active_ingredient") or "").strip()
    dea = str(row.get("dea_schedule") or "").strip()
    w_tr = str(row.get("warnings_tr") or "").strip()
    w_en = str(row.get("warnings_en") or "").strip()
    contra = str(row.get("contraindications") or "").strip()
    risk_cls, auto_tr, auto_en = classify_high_risk(name, active, dea, f"{w_en} {w_tr}")
    if auto_tr and auto_tr not in w_tr:
        w_tr = f"{w_tr}\n{auto_tr}".strip() if w_tr else auto_tr
    if auto_en and auto_en not in w_en:
        w_en = f"{w_en}\n{auto_en}".strip() if w_en else auto_en

    norm = build_search_norm(row)
    return (
        str(row.get("country") or "US").upper()[:8],
        str(row.get("gtin") or "").strip(),
        str(row.get("ndc") or "").strip(),
        name,
        active,
        str(row.get("strength") or "").strip(),
        str(row.get("dosage_form") or "").strip(),
        str(row.get("shape") or "").strip(),
        str(row.get("color") or "").strip(),
        str(row.get("imprint") or "").strip(),
        str(row.get("score") or "").strip(),
        float(row["size_mm"]) if row.get("size_mm") not in (None, "", 0) else None,
        w_tr,
        w_en,
        contra,
        str(row.get("source") or "").strip(),
        str(row.get("high_risk_class") or risk_cls).strip(),
        dea,
        str(row.get("image_ref") or "").strip(),
        norm,
    )


def insert_pills_batch(conn: sqlite3.Connection, rows: list[dict], replace_seed: bool = False) -> int:
    if not rows:
        return 0
    prepared = [prepare_pill_tuple(r) for r in rows if (r.get("name") or "").strip()]
    if replace_seed:
        # Deduplicate against existing gtin/ndc/name rows cleanly without wiping custom imports
        for tup in prepared:
            gtin, ndc, name = tup[1], tup[2], tup[3]
            if gtin:
                conn.execute("DELETE FROM pills WHERE gtin=? AND source LIKE '%Seed%'", (gtin,))
            elif ndc:
                conn.execute("DELETE FROM pills WHERE ndc=? AND name=?", (ndc, name))
            else:
                conn.execute("DELETE FROM pills WHERE name=? AND source LIKE '%Seed%'", (name,))
    conn.executemany(
        """
        INSERT INTO pills (
            country, gtin, ndc, name, active_ingredient, strength, dosage_form,
            shape, color, imprint, score, size_mm, warnings_tr, warnings_en,
            contraindications, source, high_risk_class, dea_schedule, image_ref, search_norm
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        prepared,
    )
    return len(prepared)


def seed_curated_pills(conn: sqlite3.Connection) -> int:
    existing_gtins = {
        r[0] for r in conn.execute("SELECT gtin FROM pills WHERE gtin != '' AND source LIKE '%Seed%'").fetchall()
    }
    existing_names = {
        r[0] for r in conn.execute("SELECT name FROM pills WHERE source LIKE '%Seed%'").fetchall()
    }
    missing = [
        r for r in CURATED_SEED_PILLS
        if (r.get("gtin") and r["gtin"] not in existing_gtins) or (not r.get("gtin") and r["name"] not in existing_names)
    ]
    if not missing:
        return 0
    return insert_pills_batch(conn, missing)


def ingest_titck_json(conn: sqlite3.Connection, json_path: Path) -> int:
    raw = json.loads(json_path.read_text(encoding="utf-8"))
    existing = {r[0] for r in conn.execute("SELECT gtin FROM pills WHERE gtin != ''").fetchall()}
    batch = []
    for gtin_raw, prod_name in raw.items():
        gtin = str(gtin_raw or "").strip()
        name = " ".join(str(prod_name or "").split())
        if not gtin or not name or gtin in existing:
            continue
        active, strength, form, color, shape = infer_tr_metadata(name)
        batch.append({
            "country": "TR",
            "gtin": gtin,
            "ndc": "",
            "name": name,
            "active_ingredient": active,
            "strength": strength,
            "dosage_form": form,
            "shape": shape,
            "color": color,
            "imprint": "",
            "score": "",
            "size_mm": None,
            "warnings_tr": "",
            "warnings_en": "",
            "contraindications": "",
            "source": "TİTCK / İTS",
        })
        existing.add(gtin)
    if not batch:
        return 0
    return insert_pills_batch(conn, batch)


def _iter_openfda_ndc_objects(zip_path: Path):
    """Stream OpenFDA NDC JSON results without loading giant single-line payloads via naive split."""
    with zipfile.ZipFile(zip_path, "r") as zf:
        json_names = [n for n in zf.namelist() if n.lower().endswith(".json")]
        if not json_names:
            return
        with zf.open(json_names[0], "r") as fh:
            data = json.load(fh)
            for item in data.get("results", []):
                yield item


def ingest_openfda_ndc_zip(conn: sqlite3.Connection, zip_path: Path, max_records: int = 0) -> int:
    existing_ndc = {r[0] for r in conn.execute("SELECT ndc FROM pills WHERE ndc != ''").fetchall()}
    seen_combo: set[tuple[str, str, str]] = set()
    batch = []
    inserted = 0
    for item in _iter_openfda_ndc_objects(zip_path):
        product_ndc = str(item.get("product_ndc") or "").strip()
        if not product_ndc or product_ndc in existing_ndc:
            continue
        brand = str(item.get("brand_name") or "").strip()
        generic = str(item.get("generic_name") or "").strip()
        dosage_form = str(item.get("dosage_form") or "").strip()
        actives = item.get("active_ingredients") or []
        active_names = ", ".join(str(a.get("name") or "").strip() for a in actives if a.get("name"))
        strengths = " / ".join(str(a.get("strength") or "").strip() for a in actives if a.get("strength"))
        name = brand or generic or active_names
        if not name:
            continue
        # Collapse identical brand/generic/strength duplicates across repackagers while preserving core drugs
        combo = (name.upper()[:90], active_names.upper()[:90], strengths.upper()[:40])
        if combo in seen_combo:
            continue
        seen_combo.add(combo)

        pkgs = item.get("packaging") or []
        pkg_ndc = str(pkgs[0].get("package_ndc") or "").strip() if pkgs else ""
        gtin_digits = re.sub(r"\D", "", pkg_ndc or product_ndc)
        dea = str(item.get("dea_schedule") or "").strip()
        route = ", ".join(str(r) for r in (item.get("route") or []) if r)
        labeler = str(item.get("labeler_name") or "").strip()

        w_en = ""
        if labeler or route:
            w_en = f"FDA NDC {product_ndc}" + (f" | Route: {route}" if route else "") + (f" | {labeler}" if labeler else "")

        batch.append({
            "country": "US",
            "gtin": gtin_digits,
            "ndc": product_ndc,
            "name": f"{name} ({strengths})".strip(" ()") if strengths and strengths not in name else name,
            "active_ingredient": active_names or generic,
            "strength": strengths,
            "dosage_form": dosage_form,
            "shape": "",
            "color": "",
            "imprint": "",
            "score": "",
            "size_mm": None,
            "warnings_tr": "",
            "warnings_en": w_en,
            "contraindications": "",
            "source": "OpenFDA NDC",
            "dea_schedule": dea,
        })
        existing_ndc.add(product_ndc)
        if len(batch) >= 2000:
            inserted += insert_pills_batch(conn, batch)
            batch.clear()
        if max_records > 0 and (inserted + len(batch)) >= max_records:
            break
    if batch:
        inserted += insert_pills_batch(conn, batch)
    return inserted


def _parse_pillbox_xml_bytes(xml_bytes: bytes) -> list[dict]:
    root = ET.fromstring(xml_bytes)
    out = []
    seen_keys = set()
    for img in root.findall(".//Image"):
        ndc11 = (img.findtext("NDC11") or "").strip()
        ndc9 = (img.findtext("NDC9") or "").strip()
        ndc_norm = f"{ndc9[:5]}-{ndc9[5:]}" if len(ndc9) == 9 else ndc9
        prop = (img.findtext("ProprietaryName") or "").strip()
        gen = (img.findtext("GenericName") or "").strip()
        imprint = (img.findtext("Imprint") or "").strip()
        colors = ", ".join((c.text or "").strip() for c in img.findall("Color") if (c.text or "").strip())
        shape = (img.findtext("Shape") or "").strip()
        score = (img.findtext("Score") or "").strip()
        size_raw = (img.findtext("Size") or "").strip()
        fname = (img.findtext("File/Name") or "").strip()
        size_val = None
        if size_raw:
            m = re.search(r"\d+(?:\.\d+)?", size_raw)
            if m:
                size_val = float(m.group(0))
        key = (ndc_norm or ndc11, imprint, shape, colors)
        if key in seen_keys or not (prop or gen):
            continue
        seen_keys.add(key)
        out.append({
            "country": "US",
            "gtin": ndc11,
            "ndc": ndc_norm,
            "name": prop or gen,
            "active_ingredient": gen,
            "strength": "",
            "dosage_form": shape or "Solid Oral",
            "shape": shape,
            "color": colors,
            "imprint": imprint,
            "score": score,
            "size_mm": size_val,
            "warnings_tr": "",
            "warnings_en": "",
            "contraindications": "",
            "source": "NIH Pillbox C3PI",
            "image_ref": fname,
        })
    return out


def ingest_pillbox_xml(conn: sqlite3.Connection, target: Path) -> int:
    xml_blobs: list[bytes] = []
    if target.is_file() and target.suffix.lower() == ".xml":
        xml_blobs.append(target.read_bytes())
    elif target.is_file() and target.suffix.lower() == ".zip":
        with zipfile.ZipFile(target, "r") as zf:
            for name in zf.namelist():
                if name.lower().endswith(".xml"):
                    xml_blobs.append(zf.read(name))
    elif target.is_dir():
        for p in sorted(target.rglob("*.xml")):
            xml_blobs.append(p.read_bytes())

    inserted = 0
    for blob in xml_blobs:
        rows = _parse_pillbox_xml_bytes(blob)
        for r in rows:
            ndc = r["ndc"]
            cur_id = None
            if ndc:
                hit = conn.execute("SELECT id, imprint, shape, color, image_ref FROM pills WHERE ndc=? LIMIT 1", (ndc,)).fetchone()
                if hit:
                    cur_id = hit[0]
            if cur_id is not None:
                norm = build_search_norm(r)
                conn.execute(
                    """
                    UPDATE pills SET
                        imprint = CASE WHEN imprint='' THEN ? ELSE imprint END,
                        shape = CASE WHEN shape='' THEN ? ELSE shape END,
                        color = CASE WHEN color='' THEN ? ELSE color END,
                        score = CASE WHEN score='' THEN ? ELSE score END,
                        size_mm = COALESCE(size_mm, ?),
                        image_ref = CASE WHEN image_ref='' THEN ? ELSE image_ref END,
                        search_norm = CASE WHEN length(search_norm) < length(?) THEN ? ELSE search_norm END
                    WHERE id=?
                    """,
                    (r["imprint"], r["shape"], r["color"], r["score"], r["size_mm"], r["image_ref"], norm, norm, cur_id),
                )
            else:
                inserted += insert_pills_batch(conn, [r])
    return inserted


def fetch_online_and_build(db_path: Path, cache_dir: Path, pillbox_discs: int = 3) -> dict:
    cache_dir.mkdir(parents=True, exist_ok=True)
    headers = {"User-Agent": "SiginakPortal/3.0"}
    downloaded = []

    def dl(url: str, dst: Path, timeout_s: int = 60) -> Path | None:
        if dst.is_file() and dst.stat().st_size > 1000:
            return dst
        tmp = dst.with_suffix(dst.suffix + ".part")
        try:
            req = urllib.request.Request(url, headers=headers)
            with urllib.request.urlopen(req, timeout=timeout_s) as resp, open(tmp, "wb") as out:
                while True:
                    chunk = resp.read(65536)
                    if not chunk:
                        break
                    out.write(chunk)
            tmp.replace(dst)
            downloaded.append(dst.name)
            return dst
        except Exception as exc:
            print(f"[biomed_builder] warn download failed {url}: {exc}", file=sys.stderr)
            try:
                tmp.unlink(missing_ok=True)
            except Exception:
                pass
            return None

    titck_p = dl("https://cdn.jsdelivr.net/gh/muratyasar7/titck-ilac-listesi@main/names.json", cache_dir / "titck_names.json", 40)
    ndc_p = dl("https://download.open.fda.gov/drug/ndc/drug-ndc-0001-of-0001.json.zip", cache_dir / "drug-ndc-0001-of-0001.json.zip", 180)
    xml_paths = []
    for disc in range(1, max(0, pillbox_discs) + 1):
        xp = dl(f"https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc{disc}.xml", cache_dir / f"PillProjectDisc{disc}.xml", 40)
        if xp:
            xml_paths.append(xp)

    return compile_database(
        db_path=db_path,
        titck_path=titck_p,
        openfda_ndc_zip=ndc_p,
        pillbox_paths=xml_paths,
        rebuild=True,
    )


def update_meta(conn: sqlite3.Connection, extra_sources: list[str]) -> int:
    total = int(conn.execute("SELECT COUNT(*) FROM pills").fetchone()[0])
    tr_cnt = int(conn.execute("SELECT COUNT(*) FROM pills WHERE country='TR'").fetchone()[0])
    us_cnt = int(conn.execute("SELECT COUNT(*) FROM pills WHERE country='US'").fetchone()[0])
    imp_cnt = int(conn.execute("SELECT COUNT(*) FROM pills WHERE imprint != ''").fetchone()[0])
    conn.executemany(
        "INSERT OR REPLACE INTO meta(key, value) VALUES (?, ?)",
        [
            ("schema_version", "1"),
            ("total_count", str(total)),
            ("tr_count", str(tr_cnt)),
            ("us_count", str(us_cnt)),
            ("imprint_count", str(imp_cnt)),
            ("updated_epoch", str(int(time.time()))),
            ("sources", ",".join(extra_sources)),
        ],
    )
    return total


def compile_database(
    db_path: Path,
    titck_path: Path | None = None,
    openfda_ndc_zip: Path | None = None,
    pillbox_paths: list[Path] | None = None,
    rebuild: bool = False,
) -> dict:
    db_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = db_path.with_suffix(".db.tmp") if rebuild else db_path
    if rebuild and tmp_path.exists():
        tmp_path.unlink()

    conn = sqlite3.connect(str(tmp_path), timeout=30.0)
    ensure_pill_schema(conn)
    sources = ["Seed_TR_US"]
    added_seed = seed_curated_pills(conn)
    added_titck = 0
    added_ndc = 0
    added_pillbox = 0

    if titck_path and titck_path.is_file():
        added_titck = ingest_titck_json(conn, titck_path)
        sources.append("TITCK_ITS")
    if openfda_ndc_zip and openfda_ndc_zip.is_file():
        added_ndc = ingest_openfda_ndc_zip(conn, openfda_ndc_zip)
        sources.append("OpenFDA_NDC")
    for xp in (pillbox_paths or []):
        if xp.exists():
            added_pillbox += ingest_pillbox_xml(conn, xp)
            if "NIH_Pillbox" not in sources:
                sources.append("NIH_Pillbox")

    total = update_meta(conn, sources)
    conn.commit()
    conn.execute("INSERT INTO pills_fts(pills_fts) VALUES('optimize')")
    conn.commit()
    conn.close()

    if rebuild and tmp_path != db_path:
        os.replace(tmp_path, db_path)

    size_bytes = db_path.stat().st_size if db_path.is_file() else 0
    return {
        "ok": True,
        "db_path": str(db_path),
        "total": total,
        "added_seed": added_seed,
        "added_titck": added_titck,
        "added_ndc": added_ndc,
        "added_pillbox": added_pillbox,
        "size_bytes": size_bytes,
    }


def _row_to_dict(r: tuple) -> dict:
    return {
        "id": r[0],
        "country": r[1],
        "gtin": r[2],
        "ndc": r[3],
        "name": r[4],
        "active_ingredient": r[5],
        "strength": r[6],
        "dosage_form": r[7],
        "shape": r[8],
        "color": r[9],
        "imprint": r[10],
        "score": r[11],
        "size_mm": r[12],
        "warnings_tr": r[13],
        "warnings_en": r[14],
        "contraindications": r[15],
        "source": r[16],
        "high_risk_class": r[17],
        "dea_schedule": r[18],
        "image_ref": r[19],
    }


def _expand_bilingual_terms(val: str, mapping: dict[str, list[str]]) -> list[str]:
    f = fold_tr(val)
    if not f:
        return []
    out = [f]
    for tok in f.split():
        for syn in mapping.get(tok, []):
            if syn not in out:
                out.append(syn)
    return out


def _build_fts_match(tokens: list[str]) -> str:
    clauses = []
    for t in tokens[:8]:
        c = re.sub(r"[^a-z0-9]", "", fold_tr(t))
        if not c:
            continue
        syns = PHARMA_SYNONYM_MAP.get(c)
        if syns:
            clauses.append("(" + " OR ".join(f'"{s}"*' for s in syns) + ")")
        else:
            clauses.append(f'"{c}"*')
    return " AND ".join(clauses)


def _build_fts_or_clause(terms: list[str]) -> str:
    parts = []
    for t in terms:
        clean = [re.sub(r"[^a-z0-9]", "", fold_tr(w)) for w in t.split()]
        clean = [c for c in clean if c]
        if len(clean) == 1:
            parts.append(f'"{clean[0]}"*')
        elif clean:
            parts.append("(" + " AND ".join(f'"{c}"*' for c in clean) + ")")
    return "(" + " OR ".join(parts) + ")" if parts else ""


def query_pills(
    conn: sqlite3.Connection,
    q: str = "",
    gtin: str = "",
    imprint: str = "",
    shape: str = "",
    color: str = "",
    country: str = "",
    limit: int = 25,
) -> dict:
    t0 = time.perf_counter()
    limit = max(1, min(100, int(limit or 25)))

    cols = (
        "p.id, p.country, p.gtin, p.ndc, p.name, p.active_ingredient, p.strength, "
        "p.dosage_form, p.shape, p.color, p.imprint, p.score, p.size_mm, p.warnings_tr, "
        "p.warnings_en, p.contraindications, p.source, p.high_risk_class, p.dea_schedule, p.image_ref"
    )

    extra_wheres = []
    extra_params: list = []
    if country.strip():
        extra_wheres.append("UPPER(p.country) = ?")
        extra_params.append(country.strip().upper())

    fts_filters: list[str] = []
    shape_syns = _expand_bilingual_terms(shape, SHAPE_BILINGUAL)
    if shape_syns:
        fts_filters.append(_build_fts_or_clause(shape_syns))

    color_syns = _expand_bilingual_terms(color, COLOR_BILINGUAL)
    if color_syns:
        fts_filters.append(_build_fts_or_clause(color_syns))

    def join_fts_expr(base_expr: str) -> str:
        parts = [p for p in [base_expr, *fts_filters] if p]
        return " AND ".join(f"({p})" for p in parts) if len(parts) > 1 else (parts[0] if parts else "")

    rows = []
    seen_ids = set()

    # 1. Exact Barcode / GTIN / NDC fast indexed lookup
    gtin_clean = re.sub(r"\D", "", gtin or "")
    if gtin_clean:
        cands = {gtin_clean, gtin_clean.zfill(14), gtin_clean.lstrip("0")}
        if len(gtin_clean) == 13:
            cands.add("0" + gtin_clean)
        cands = {c for c in cands if c}
        ph = ",".join("?" for _ in cands)
        sql = f"SELECT {cols} FROM pills p WHERE p.gtin IN ({ph}) LIMIT ?"
        for r in conn.execute(sql, [*cands, limit]).fetchall():
            if r[0] not in seen_ids:
                seen_ids.add(r[0])
                rows.append(_row_to_dict(r))

    # 2. Exact / separator-agnostic imprint lookup if imprint parameter provided
    imp_comp = compact_code(imprint)
    if imp_comp and len(rows) < limit:
        match_expr = join_fts_expr(_build_fts_match([imp_comp]))
        if match_expr:
            where_sql = " AND ".join(["pills_fts MATCH ?", *extra_wheres])
            sql = f"""
                SELECT {cols} FROM pills p
                JOIN pills_fts ON pills_fts.rowid = p.id
                WHERE {where_sql}
                ORDER BY
                    CASE WHEN LOWER(REPLACE(REPLACE(p.imprint,';',''),' ','')) = ? THEN 0
                         WHEN p.imprint != '' AND LOWER(p.search_norm) LIKE ? THEN 1
                         ELSE 2 END,
                    CASE WHEN p.source LIKE '%Seed%' THEN 0 ELSE 1 END,
                    bm25(pills_fts)
                LIMIT ?
            """
            params = [match_expr, *extra_params, imp_comp, f"%{imp_comp}%", limit * 2]
            for r in conn.execute(sql, params).fetchall():
                if r[0] not in seen_ids:
                    seen_ids.add(r[0])
                    rows.append(_row_to_dict(r))
                    if len(rows) >= limit:
                        break

    # 3. FTS5 search over combined tokens + optional shape/color FTS filters
    if len(rows) < limit:
        q_tokens = fold_tr(q).split()
        comp_q = compact_code(q)
        if comp_q and comp_q not in q_tokens and re.match(r"^[a-z0-9]+$", comp_q) and len(q_tokens) <= 2:
            if len(q_tokens) > 1:
                std_expr = _build_fts_match(q_tokens)
                base_expr = f"(({std_expr}) OR (\"{comp_q}\"*))"
            else:
                base_expr = _build_fts_match(q_tokens)
        else:
            base_expr = _build_fts_match(q_tokens)

        match_expr = join_fts_expr(base_expr)
        if match_expr:
            where_sql = " AND ".join(["pills_fts MATCH ?", *extra_wheres])
            sql = f"""
                SELECT {cols} FROM pills p
                JOIN pills_fts ON pills_fts.rowid = p.id
                WHERE {where_sql}
                ORDER BY
                    CASE WHEN p.source LIKE '%Seed%' THEN 0
                         WHEN LOWER(REPLACE(REPLACE(p.imprint,';',''),' ','')) = ? THEN 0
                         ELSE 1 END,
                    bm25(pills_fts, 4.0, 3.0, 5.0, 1.5, 1.5, 4.0, 1.0)
                LIMIT ?
            """
            params = [match_expr, *extra_params, comp_q or "", limit * 2]
            for r in conn.execute(sql, params).fetchall():
                if r[0] not in seen_ids:
                    seen_ids.add(r[0])
                    rows.append(_row_to_dict(r))
                    if len(rows) >= limit:
                        break
        elif extra_wheres:
            where_sql = " AND ".join(extra_wheres)
            sql = f"""
                SELECT {cols} FROM pills p
                WHERE {where_sql}
                ORDER BY CASE WHEN p.source LIKE '%Seed%' THEN 0 ELSE 1 END, p.id ASC
                LIMIT ?
            """
            for r in conn.execute(sql, [*extra_params, limit]).fetchall():
                if r[0] not in seen_ids:
                    seen_ids.add(r[0])
                    rows.append(_row_to_dict(r))

    elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
    return {
        "ok": True,
        "count": len(rows),
        "query_ms": elapsed_ms,
        "disclaimer_tr": MANDATORY_DISCLAIMER_TR,
        "disclaimer_en": MANDATORY_DISCLAIMER_EN,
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
    try:
        total = int(meta.get("total_count") or conn.execute("SELECT COUNT(*) FROM pills").fetchone()[0])
    except Exception:
        total = 0
    conn.close()
    return {
        "ok": True,
        "exists": True,
        "db_path": str(db_path),
        "total_count": total,
        "tr_count": int(meta.get("tr_count") or 0),
        "us_count": int(meta.get("us_count") or 0),
        "imprint_count": int(meta.get("imprint_count") or 0),
        "sources": meta.get("sources", ""),
        "size_bytes": db_path.stat().st_size,
    }


def serve_stdio(db_path: Path) -> None:
    """Persistent zero-port stdlib SQLite query worker reading JSON lines from stdin."""
    conn = None
    cached_mtime = -1

    def get_ro_conn() -> sqlite3.Connection:
        nonlocal conn, cached_mtime
        if not db_path.is_file():
            compile_database(db_path, rebuild=False)
        st = db_path.stat()
        mtime = getattr(st, "st_mtime_ns", int(st.st_mtime * 1e9))
        if conn is None or mtime != cached_mtime:
            if conn is not None:
                try:
                    conn.close()
                except Exception:
                    pass
            conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=15.0)
            conn.execute("PRAGMA cache_size=-16000")
            cached_mtime = mtime
        return conn

    # Pre-warm immediately on startup
    try:
        get_ro_conn()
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
                get_ro_conn()
                resp = get_status(db_path)
            else:
                c = get_ro_conn()
                resp = query_pills(
                    c,
                    q=str(req.get("q") or ""),
                    gtin=str(req.get("gtin") or ""),
                    imprint=str(req.get("imprint") or ""),
                    shape=str(req.get("shape") or ""),
                    color=str(req.get("color") or ""),
                    country=str(req.get("country") or ""),
                    limit=int(req.get("limit") or 25),
                )
        except Exception as exc:
            resp = {"ok": False, "error": str(exc), "results": []}
        sys.stdout.write(json.dumps(resp, ensure_ascii=False) + "\n")
        sys.stdout.flush()


def run_self_test(tmp_db: Path) -> None:
    if tmp_db.exists():
        tmp_db.unlink()
    build_info = compile_database(tmp_db, rebuild=True)
    assert build_info["total"] >= 20, f"Expected >=20 seed pills, got {build_info}"

    conn = sqlite3.connect(f"file:{tmp_db}?mode=ro", uri=True)
    for term, expected_sub in [
        ("PAROL", "Paracetamol"),
        ("M367", "Hydrocodone"),
        ("AUGMENTIN", "Amoxicillin"),
        ("ağrı", "Paracetamol"),
        ("kirmizi", "Rivaroxaban"),
    ]:
        res = query_pills(conn, q=term)
        assert res["ok"] and res["count"] >= 1, f"Query failed for {term}: {res}"
        assert res["query_ms"] < 50.0, f"Query too slow ({res['query_ms']} ms) for {term}"
        joined = json.dumps(res["results"], ensure_ascii=False)
        assert expected_sub.lower() in joined.lower(), f"{term} did not match {expected_sub}"

    gtin_res = query_pills(conn, gtin="8699514010012")
    assert gtin_res["count"] >= 1 and "PAROL" in gtin_res["results"][0]["name"]

    dig_res = query_pills(conn, q="DIGOXIN")
    assert dig_res["results"][0]["high_risk_class"] == "cardiac_glycoside"
    conn.close()
    print(json.dumps({"self_test": "OK", "records": build_info["total"], "size_bytes": build_info["size_bytes"]}))


def main() -> None:
    ap = argparse.ArgumentParser(description="Siginak Offline BioMed DB Builder & Query Engine")
    ap.add_argument("--db", default=str(DEFAULT_DB_PATH), help="Target pill_catalog.db path")
    ap.add_argument("--seed-only", action="store_true", help="Initialize offline curated seed DB")
    ap.add_argument("--titck", default="", help="Path to TİTCK names.json")
    ap.add_argument("--openfda-ndc", default="", help="Path to drug-ndc-0001-of-0001.json.zip")
    ap.add_argument("--pillbox-xml", nargs="*", default=[], help="Pillbox XML files, directories, or zips")
    ap.add_argument("--rebuild", action="store_true", help="Atomic rebuild into .tmp then replace")
    ap.add_argument("--pull-online", action="store_true", help="Download public dumps to cache dir and build DB")
    ap.add_argument("--cache-dir", default="", help="Directory for downloaded build cache")
    ap.add_argument("--pillbox-discs", type=int, default=3, help="Number of NLM C3PI XML discs to fetch in --pull-online")
    ap.add_argument("--query", default="", help="Search text / imprint / ingredient")
    ap.add_argument("--gtin", default="", help="Barcode GTIN/EAN")
    ap.add_argument("--imprint", default="", help="Physical pill imprint")
    ap.add_argument("--shape", default="", help="Pill shape filter")
    ap.add_argument("--color", default="", help="Pill color filter")
    ap.add_argument("--limit", type=int, default=20)
    ap.add_argument("--status", action="store_true", help="Print DB JSON status")
    ap.add_argument("--serve-stdio", action="store_true", help="Serve persistent JSON-line queries over stdin/stdout")
    ap.add_argument("--self-test", action="store_true", help="Run air-gapped self test")
    args = ap.parse_args()

    db_path = Path(args.db)
    if args.self_test:
        tmp = Path(os.environ.get("TMPDIR", "/tmp")) / f"sig_pill_selftest_{os.getpid()}.db"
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

    if args.query or args.gtin or args.imprint or args.shape or args.color:
        if not db_path.is_file():
            compile_database(db_path, rebuild=False)
        conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=10.0)
        res = query_pills(conn, q=args.query, gtin=args.gtin, imprint=args.imprint, shape=args.shape, color=args.color, limit=args.limit)
        conn.close()
        print(json.dumps(res, ensure_ascii=False))
        return

    if args.pull_online:
        cdir = Path(args.cache_dir) if args.cache_dir else (db_path.parent / "_build_cache")
        res = fetch_online_and_build(db_path, cdir, pillbox_discs=args.pillbox_discs)
        print(json.dumps(res, ensure_ascii=False))
        return

    titck_p = Path(args.titck) if args.titck else None
    ndc_p = Path(args.openfda_ndc) if args.openfda_ndc else None
    xml_ps = [Path(x) for x in args.pillbox_xml if x]
    res = compile_database(db_path, titck_path=titck_p, openfda_ndc_zip=ndc_p, pillbox_paths=xml_ps, rebuild=args.rebuild)
    print(json.dumps(res, ensure_ascii=False))


if __name__ == "__main__":
    main()
