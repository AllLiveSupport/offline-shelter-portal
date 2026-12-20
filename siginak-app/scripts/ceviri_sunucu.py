#!/usr/bin/env python3
"""
SIĞINAK PORTAL — Offline Bidirectional Neural Translation Server
Uses CTranslate2 (int8) + SentencePiece with Argos OpenTech models.
Zero PyTorch/Stanza bloat; runs on both portable Linux & Windows Python 3.12.
"""
import argparse
import base64
import http.server
import io
import json
import os
import re
import socketserver
import sys
import threading

for _io in (sys.stdin, sys.stdout, sys.stderr):
    try:
        if hasattr(_io, "reconfigure"):
            _io.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent
MODELS_DIR = BASE_DIR / "models"

_LOCK = threading.Lock()
_META_LOCK = threading.Lock()
_DISCOVER_LOCK = threading.Lock()
_LOADED = {}  # (src, tgt) -> (ctranslate2.Translator, sp_src, sp_tgt)
_META = {}    # (src, tgt) -> dict

TR_CHARS_RE = re.compile(r"[çğıİöşüÇĞIÖŞÜ]")
TR_WORDS_RE = re.compile(
    r"\b(ve|ile|için|icin|bir|bu|şu|su|olarak|veya|nasıl|nasil|nedir|nerede|evet|hayır|hayir|acil|yardım|yardim|doktor|kanama|kırık|kirik|hastane|deprem|yangın|yangin|lutfen|lütfen)\b",
    re.I,
)
AR_RANGE_RE = re.compile(r"[\u0600-\u06FF]")
FA_HINT_RE = re.compile(r"[پچژگکیکگ]|\b(است|برای|در|این|آب|کمک|بیمارستان)\b")
CYR_RANGE_RE = re.compile(r"[\u0400-\u04FF]")
RU_CHAR_RE = re.compile(r"[ыэёъЫЭЁЪ]")
UK_HINT_RE = re.compile(r"[іїєґІЇЄҐ]|\b(це|допомога|дякую|будь ласка)\b", re.I)
DE_HINT_RE = re.compile(r"[äöüßÄÖÜ]|\b(und|der|die|das|mit|für|ist|nicht|bitte|hilfe|wasser|krankenhaus)\b", re.I)
FR_HINT_RE = re.compile(r"[éèêëàâùûôîïçœæÉÈÊËÀÂÙÛÔÎÏÇŒÆ]|\b(le|la|les|des|avec|pour|est|pas|eau|aide|hôpital)\b", re.I)
ES_HINT_RE = re.compile(r"[áéíóúñü¿¡ÁÉÍÓÚÑÜ]|\b(el|los|las|para|con|por|agua|ayuda|hospital|emergencia)\b", re.I)

LANG_NAMES = {
    "tr": "Türkçe (TR)",
    "en": "İngilizce (EN)",
    "de": "Almanca (DE)",
    "fr": "Fransızca (FR)",
    "ar": "Arapça (AR)",
    "ru": "Rusça (RU)",
    "fa": "Farsça (FA)",
    "es": "İspanyolca (ES)",
    "uk": "Ukraynaca (UK)",
}

PACK_DEFS = [
    ("ar", "Arapça (AR ↔ EN)"),
    ("de", "Almanca (DE ↔ EN)"),
    ("ru", "Rusça (RU ↔ EN)"),
    ("fr", "Fransızca (FR ↔ EN)"),
    ("fa", "Farsça (FA ↔ EN)"),
    ("es", "İspanyolca (ES ↔ EN)"),
    ("uk", "Ukraynaca (UK ↔ EN)"),
    ("tr", "Türkçe (TR ↔ EN)"),
]


def _all_model_dirs() -> list[Path]:
    dirs = [MODELS_DIR]
    raw_extra = os.environ.get("SIGINAK_EXTRA_ROOTS", "")
    for item in raw_extra.split(os.pathsep):
        p = item.strip()
        if not p:
            continue
        cand = Path(p) / "05_TARAYICI_VE_CEVIRI" / "Argos_LibreTranslate" / "models"
        if cand not in dirs:
            dirs.append(cand)
    return dirs


def discover_models():
    with _DISCOVER_LOCK:
        found = {}
        for mdir in _all_model_dirs():
            if not mdir.is_dir():
                continue
            for d in sorted(mdir.iterdir()):
                if not d.is_dir():
                    continue
                meta_p = d / "metadata.json"
                model_dir = d / "model"
                if not meta_p.is_file() or not model_dir.is_dir() or not (model_dir / "model.bin").is_file():
                    continue
                try:
                    meta = json.loads(meta_p.read_text(encoding="utf-8", errors="ignore"))
                    src = (meta.get("from_code") or "").strip().lower()
                    tgt = (meta.get("to_code") or "").strip().lower()
                    if src and tgt and (src, tgt) not in found:
                        found[(src, tgt)] = {"dir": d, "meta": meta}
                except Exception:
                    continue
        with _META_LOCK:
            _META.clear()
            _META.update(found)


def _snapshot_meta() -> dict:
    with _META_LOCK:
        return dict(_META)


def get_translator(src: str, tgt: str):
    key = (src, tgt)
    with _LOCK:
        if key in _LOADED:
            return _LOADED[key]
        info = _snapshot_meta().get(key)
        if not info:
            discover_models()
            info = _snapshot_meta().get(key)
        if not info:
            return None
        import ctranslate2
        import sentencepiece as spm

        d = info["dir"]
        model_dir = d / "model"
        sp_src = spm.SentencePieceProcessor()
        sp_tgt = spm.SentencePieceProcessor()
        cand_src = [d / "sentencepiece.model", d / "source.model", model_dir / "sentencepiece.model"]
        cand_tgt = [d / "target.model", d / "sentencepiece.model", model_dir / "sentencepiece.model"]
        src_p = next((p for p in cand_src if p.is_file()), None)
        tgt_p = next((p for p in cand_tgt if p.is_file()), None)
        if not src_p or not tgt_p:
            return None
        sp_src.load(str(src_p))
        sp_tgt.load(str(tgt_p))
        threads = max(1, min(os.cpu_count() or 4, 6))
        tr = ctranslate2.Translator(str(model_dir), device="cpu", compute_type="int8", intra_threads=threads)
        _LOADED[key] = (tr, sp_src, sp_tgt)
        return _LOADED[key]


def detect_source_lang(text: str, target: str) -> str:
    if AR_RANGE_RE.search(text):
        return "fa" if FA_HINT_RE.search(text) else "ar"
    if CYR_RANGE_RE.search(text):
        if UK_HINT_RE.search(text):
            return "uk"
        if RU_CHAR_RE.search(text):
            return "ru"
        return "ru"
    if TR_CHARS_RE.search(text):
        return "tr"
    scores = {
        "tr": len(TR_WORDS_RE.findall(text)),
        "de": len(DE_HINT_RE.findall(text)),
        "fr": len(FR_HINT_RE.findall(text)),
        "es": len(ES_HINT_RE.findall(text)),
    }
    best_lang, best_score = max(scores.items(), key=lambda kv: kv[1])
    if best_score >= 2 or (best_score == 1 and len(text.split()) <= 6):
        if best_lang != target:
            return best_lang
    if target == "en":
        return "tr"
    return "en"


def _normalize_pdf_lines(text: str) -> list[str]:
    """Preserve blank paragraph breaks while joining soft mid-sentence PDF line wraps."""
    raw_lines = text.splitlines()
    paragraphs = []
    cur = []
    for ln in raw_lines:
        s = ln.strip()
        if not s:
            if cur:
                paragraphs.append(" ".join(cur))
                cur = []
            paragraphs.append("")
        else:
            if cur and cur[-1].endswith("-") and len(cur[-1]) > 2 and s[0].islower():
                cur[-1] = cur[-1][:-1] + s
            else:
                cur.append(s)
    if cur:
        paragraphs.append(" ".join(cur))
    return paragraphs


def _split_chunk_safe(sent: str, limit: int = 200) -> list[str]:
    if len(sent) <= limit:
        return [sent]

    def _pack_units(units: list[str], sep: str = " ") -> list[str]:
        res, cur = [], ""
        for u in units:
            u = u.strip()
            if not u:
                continue
            if len(u) > limit:
                if cur:
                    res.append(cur)
                    cur = ""
                if sep != " ":
                    res.extend(_pack_words(u))
                else:
                    for i in range(0, len(u), limit):
                        res.append(u[i : i + limit])
            elif cur and len(cur) + len(sep) + len(u) > limit:
                res.append(cur)
                cur = u
            else:
                cur = f"{cur}{sep}{u}".strip() if cur else u
        if cur:
            res.append(cur)
        return res

    def _pack_words(txt: str) -> list[str]:
        return _pack_units(txt.split(), " ")

    clauses = re.split(r"(?<=[;:\u2014\u2013,])\s+", sent)
    if len(clauses) > 1:
        return _pack_units(clauses, " ")
    return _pack_words(sent)


def translate_direct(text: str, src: str, tgt: str) -> str:
    if not text or not text.strip() or src == tgt:
        return text
    pair = get_translator(src, tgt)
    if not pair:
        raise RuntimeError(f"Model yuklu degil: {src}->{tgt}")
    tr, sp_src, sp_tgt = pair

    lines = _normalize_pdf_lines(text)
    out_lines = []
    batch_tokens = []
    batch_positions = []  # (line_idx, sent_idx)
    line_slots = []

    sent_split_re = re.compile(r"(?<!Dr)(?<!vs)(?<!vb)(?<!St)(?<!No)(?<!mg)(?<!ml)(?<!Fig)(?<!Eq)(?<=[.!?؟。…])\s+")
    for l_idx, ln in enumerate(lines):
        if not ln.strip():
            line_slots.append([])
            continue
        raw_sents = [s for s in sent_split_re.split(ln.strip()) if s]
        sents = []
        for s in raw_sents:
            sents.extend(_split_chunk_safe(s, 260))
        line_slots.append([""] * len(sents))
        for s_idx, sent in enumerate(sents):
            pieces = sp_src.encode(sent, out_type=str)
            if pieces:
                batch_tokens.append(pieces)
                batch_positions.append((l_idx, s_idx))

    if batch_tokens:
        for start in range(0, len(batch_tokens), 24):
            chunk = batch_tokens[start : start + 24]
            pos_chunk = batch_positions[start : start + 24]
            results = tr.translate_batch(chunk, beam_size=2, max_decoding_length=512)
            for (li, si), res in zip(pos_chunk, results):
                hyp = [tok for tok in (res.hypotheses[0] if res.hypotheses else []) if tok not in ("<s>", "</s>", "<pad>", "<unk>")]
                decoded = sp_tgt.decode(hyp).strip() if hyp else ""
                line_slots[li][si] = decoded

    for l_idx, ln in enumerate(lines):
        if not ln.strip():
            out_lines.append("")
        else:
            out_lines.append(" ".join(x for x in line_slots[l_idx] if x))
    return "\n".join(out_lines)


def translate_text(text: str, src: str, tgt: str) -> tuple[str, str, str]:
    meta = _snapshot_meta()
    if not meta:
        discover_models()
        meta = _snapshot_meta()
    if src == "auto":
        src = detect_source_lang(text, tgt)
    if src == tgt:
        return text, src, tgt
    if (src, tgt) in meta:
        return translate_direct(text, src, tgt), src, tgt
    if (src, tgt) not in meta:
        discover_models()
        meta = _snapshot_meta()
        if (src, tgt) in meta:
            return translate_direct(text, src, tgt), src, tgt
    if src != "en" and tgt != "en" and (src, "en") in meta and ("en", tgt) in meta:
        mid = translate_direct(text, src, "en")
        return translate_direct(mid, "en", tgt), src, tgt
    raise RuntimeError(f"{src.upper()}->{tgt.upper()} ceviri paketi yuklu degil. Kurulum Merkezinden indirin.")


class TranslateHandler(http.server.BaseHTTPRequestHandler):
    def _send_json(self, code: int, obj):
        raw = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        try:
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            self.wfile.write(raw)
        except BrokenPipeError:
            pass

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.end_headers()

    def do_GET(self):
        p = urllib.parse.urlparse(self.path).path
        if p.startswith("/api/translate"):
            p = p[len("/api/translate") :] or "/"
        discover_models()
        meta_snap = _snapshot_meta()
        if p == "/health":
            self._send_json(200, {"status": "ok", "pairs": [f"{a}->{b}" for a, b in sorted(meta_snap.keys())]})
        elif p == "/languages":
            by_src = {}
            for src, tgt in sorted(meta_snap.keys()):
                by_src.setdefault(src, set()).add(tgt)
            # Advertise English-bridged pivot targets (e.g. AR -> EN -> TR) automatically
            all_srcs = list(by_src.keys())
            en_targets = set(by_src.get("en", set()))
            for src in all_srcs:
                if src != "en" and "en" in by_src[src]:
                    for pt in en_targets:
                        if pt != src:
                            by_src[src].add(pt)
            if not by_src:
                by_src = {"en": {"tr"}, "tr": {"en"}}
            out = [{"code": c, "name": LANG_NAMES.get(c, c.upper()), "targets": sorted(ts)} for c, ts in sorted(by_src.items())]
            self._send_json(200, out)
        elif p == "/available-packs":
            packs = [
                {
                    "code": code,
                    "name": label,
                    "installed": (code == "en" and any(True for _ in meta_snap))
                    or ((code, "en") in meta_snap and ("en", code) in meta_snap),
                    "has_to_en": (code, "en") in meta_snap,
                    "has_from_en": ("en", code) in meta_snap,
                }
                for code, label in PACK_DEFS
            ]
            self._send_json(200, {"packs": packs})
        else:
            self._send_json(404, {"error": "Not found"})

    def do_POST(self):
        p = urllib.parse.urlparse(self.path).path
        if p.startswith("/api/translate"):
            p = p[len("/api/translate") :] or "/"
        try:
            n = int(self.headers.get("Content-Length", "0") or 0)
            if n < 0 or n > 64 * 1024 * 1024:
                self._send_json(413, {"error": "İstek boyutu çok büyük"})
                return
            body = json.loads(self.rfile.read(n).decode("utf-8")) if n > 0 else {}
        except Exception:
            self._send_json(400, {"error": "Geçersiz JSON gövdesi"})
            return

        if p == "/translate":
            q = body.get("q") or ""
            src = (body.get("source") or "auto").lower()
            tgt = (body.get("target") or "tr").lower()
            try:
                out, r_src, r_tgt = translate_text(q, src, tgt)
                self._send_json(200, {"translatedText": out, "source": r_src, "target": r_tgt, "engine": "ctranslate2"})
            except Exception as e:
                self._send_json(400, {"error": str(e)})
        elif p == "/translate-batch":
            items = (body.get("items") or [])[:1200]
            src = (body.get("source") or "auto").lower()
            tgt = (body.get("target") or "tr").lower()
            out_items = []
            try:
                for it in items:
                    tr_txt, _, _ = translate_text(str(it)[:32000], src, tgt)
                    out_items.append(tr_txt)
                self._send_json(200, {"translatedItems": out_items})
            except Exception as e:
                self._send_json(400, {"error": str(e)})
        elif p == "/translate-file":
            fname = body.get("filename") or "belge.txt"
            src = (body.get("source") or "auto").lower()
            tgt = (body.get("target") or "tr").lower()
            try:
                raw = base64.b64decode(body.get("content_b64") or "")
                total_pages = 1
                processed_pages = 1
                truncated = False
                max_pages = max(1, min(400, int(body.get("max_pages") or 300)))
                max_chars = max(1000, min(600000, int(body.get("max_chars") or 500000)))
                if fname.lower().endswith(".pdf"):
                    import pymupdf as fitz

                    doc = fitz.open("pdf", raw)
                    total_pages = len(doc)
                    processed_pages = min(total_pages, max_pages)
                    if total_pages > max_pages:
                        truncated = True
                    txt = "\n\n".join(pg.get_text("text") for pg in doc[:max_pages]).strip()
                    doc.close()
                else:
                    txt = raw.decode("utf-8", errors="ignore")
                if len(txt) > max_chars:
                    truncated = True
                    txt = txt[:max_chars]
                extract_only = bool(body.get("extract_only"))
                if extract_only:
                    out, r_src, r_tgt = "", (src if src != "auto" else "auto"), tgt
                else:
                    out, r_src, r_tgt = translate_text(txt, src, tgt)
                self._send_json(
                    200,
                    {
                        "sourceText": txt,
                        "translatedText": out,
                        "source": r_src,
                        "target": r_tgt,
                        "extractOnly": extract_only,
                        "truncated": truncated,
                        "totalPages": total_pages,
                        "processedPages": processed_pages,
                    },
                )
            except Exception as e:
                self._send_json(400, {"error": str(e)})
        elif p == "/install-pack":
            code = (body.get("code") or "").strip().lower()
            if not code:
                self._send_json(400, {"ok": False, "error": "Dil kodu gerekli"})
                return
            try:
                idx_url = "https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json"
                idx = json.loads(urllib.request.urlopen(urllib.request.Request(idx_url, headers={"User-Agent": "Mozilla/5.0"}), timeout=20).read().decode("utf-8"))
                matches = [x for x in idx if {x.get("from_code"), x.get("to_code")} == {code, "en"} and x.get("links")]
                if not matches:
                    self._send_json(404, {"ok": False, "error": f"{code}↔en Argos paketi bulunamadı"})
                    return
                MODELS_DIR.mkdir(parents=True, exist_ok=True)
                models_resolved = MODELS_DIR.resolve()
                installed = []
                for pkg in matches:
                    url = next((u for u in pkg["links"] if str(u).startswith("https://")), None)
                    if not url:
                        continue
                    data = urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"}), timeout=120).read()
                    with zipfile.ZipFile(io.BytesIO(data)) as zf:
                        for info in zf.infolist():
                            rel = Path(info.filename.replace("\\", "/"))
                            if rel.is_absolute() or ".." in rel.parts:
                                continue
                            target = (MODELS_DIR / rel).resolve()
                            if not str(target).startswith(str(models_resolved) + os.sep) and target != models_resolved:
                                continue
                            if info.is_dir():
                                target.mkdir(parents=True, exist_ok=True)
                            else:
                                target.parent.mkdir(parents=True, exist_ok=True)
                                with zf.open(info) as src_f, open(target, "wb") as dst_f:
                                    dst_f.write(src_f.read())
                    installed.append(f"{pkg['from_code']}→{pkg['to_code']}")
                discover_models()
                self._send_json(200, {"ok": True, "installed": installed})
            except Exception as e:
                self._send_json(500, {"ok": False, "error": str(e)})
        elif p == "/reload":
            with _LOCK:
                _LOADED.clear()
            discover_models()
            meta_snap = _snapshot_meta()
            self._send_json(200, {"ok": True, "pairs": [f"{a}->{b}" for a, b in sorted(meta_snap.keys())]})
        else:
            self._send_json(404, {"error": "Not found"})

    def log_message(self, *a):
        pass


class ThreadedHTTP(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=15000)
    args = ap.parse_args()
    discover_models()
    srv = ThreadedHTTP((args.host, args.port), TranslateHandler)
    print(f"Argos CTranslate2 hazir: http://{args.host}:{args.port} ({len(_META)} model)", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()

