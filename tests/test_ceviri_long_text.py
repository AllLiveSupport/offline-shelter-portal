#!/usr/bin/env python3
"""Unit tests for long-text translation in ceviri_sunucu.py."""

import base64
import http.client
import json
import sys
import threading
import types
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent.parent / "siginak-app" / "scripts"
sys.path.insert(0, str(SCRIPTS_DIR))
import ceviri_sunucu as cs  # noqa: E402


class _FakeSp:
    def encode(self, s, out_type=str):
        return s.split()

    def decode(self, pieces):
        return " ".join(pieces)


class _FakeRes:
    def __init__(self, tokens):
        self.hypotheses = [tokens]


class _FakeTranslator:
    last_max_decoding_length = None

    def translate_batch(self, chunk, beam_size=2, max_decoding_length=320):
        _FakeTranslator.last_max_decoding_length = max_decoding_length
        # Prefix every token cleanly with "TR:" so we can assert zero dropped tokens/sentences.
        return [_FakeRes(["TR:" + tok for tok in toks]) for toks in chunk]


class TestCeviriLongText(unittest.TestCase):
    def setUp(self):
        self._orig_meta = dict(cs._META)
        self._orig_loaded = dict(cs._LOADED)
        cs._META = {("en", "tr"): {"dir": Path("."), "meta": {"from_code": "en", "to_code": "tr"}}}
        cs._LOADED = {("en", "tr"): (_FakeTranslator(), _FakeSp(), _FakeSp())}
        cs.discover_models = lambda: None

    def tearDown(self):
        cs._META = self._orig_meta
        cs._LOADED = self._orig_loaded

    def test_split_chunk_safe_preserves_long_clauses_and_long_tokens(self):
        clauses = ", ".join(f"item{i}_long_segment_data" for i in range(40))
        chunks = cs._split_chunk_safe(clauses, limit=200)
        self.assertGreater(len(chunks), 3)
        self.assertTrue(all(len(c) <= 200 for c in chunks))
        rejoined = ", ".join(c.rstrip(",") for c in chunks)
        for i in range(40):
            self.assertIn(f"item{i}_long_segment_data", rejoined)

        giant_token = "A" * 520
        tok_chunks = cs._split_chunk_safe(giant_token, limit=200)
        self.assertEqual("".join(tok_chunks), giant_token)
        self.assertTrue(all(len(c) <= 200 for c in tok_chunks))

    def test_translate_long_book_chapter_without_truncation(self):
        para = (
            "Emergency shelter water filtration boils safely for three minutes above two thousand meters. "
            "Store potassium permanganate and unscented chlorine away from sunlight; check sealing gaskets monthly."
        )
        book = "\n\n".join(f"Section {i}: {para}" for i in range(1, 141))
        self.assertGreater(len(book), 26000)

        out, src, tgt = cs.translate_text(book, "en", "tr")
        self.assertEqual(src, "en")
        self.assertEqual(tgt, "tr")
        self.assertGreaterEqual(_FakeTranslator.last_max_decoding_length, 512)
        out_paras = out.split("\n\n")
        self.assertEqual(len(out_paras), 140)
        self.assertIn("TR:1:", out_paras[0])
        self.assertIn("TR:140:", out_paras[-1])
        self.assertIn("TR:monthly.", out_paras[-1])

    def test_http_endpoints_large_batch_and_file_extract_ceiling(self):
        orig_pymupdf = sys.modules.get("pymupdf")
        try:
            import pymupdf  # real PyMuPDF installed in dev env
            pdf_doc = pymupdf.open()
            for i in range(120):
                pg = pdf_doc.new_page()
                pg.insert_text((72, 72), f"BookPage {i + 1} field triage content marker.")
            pdf_bytes = pdf_doc.tobytes()
            pdf_doc.close()
        except Exception:
            fake_mod = types.ModuleType("pymupdf")

            class _FakePage:
                def __init__(self, idx):
                    self._idx = idx

                def get_text(self, mode="text"):
                    return f"BookPage {self._idx + 1} field triage content marker."

            class _FakeDoc(list):
                def close(self):
                    pass

            fake_mod.open = lambda *a, **kw: _FakeDoc([_FakePage(i) for i in range(120)])
            sys.modules["pymupdf"] = fake_mod
            pdf_bytes = b"%PDF-1.4\n%%EOF\n"

        srv = cs.ThreadedHTTP(("127.0.0.1", 0), cs.TranslateHandler)
        port = srv.server_address[1]
        th = threading.Thread(target=srv.serve_forever, daemon=True)
        th.start()
        try:
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
            # 1) /translate-batch handles >8000 char blocks without slicing
            big_item = " ".join(f"word{i}" for i in range(2500))  # ~19,700 chars
            self.assertGreater(len(big_item), 15000)
            conn.request(
                "POST",
                "/api/translate/translate-batch",
                body=json.dumps({"items": [big_item], "source": "en", "target": "tr"}),
                headers={"Content-Type": "application/json"},
            )
            r1 = json.loads(conn.getresponse().read().decode("utf-8"))
            self.assertIn("TR:word2499", r1["translatedItems"][0])

            # 2) /translate-file processes 120-page PDF (> old 50 page limit) and extract_only
            b64_pdf = base64.b64encode(pdf_bytes).decode("ascii")
            conn.request(
                "POST",
                "/api/translate/translate-file",
                body=json.dumps({
                    "filename": "book120.pdf",
                    "content_b64": b64_pdf,
                    "source": "en",
                    "target": "tr",
                    "extract_only": True,
                }),
                headers={"Content-Type": "application/json"},
            )
            r2 = json.loads(conn.getresponse().read().decode("utf-8"))
            self.assertFalse(r2["truncated"])
            self.assertEqual(r2["processedPages"], 120)
            self.assertEqual(r2["totalPages"], 120)
            self.assertTrue(r2["extractOnly"])
            self.assertIn("BookPage 120 field triage content marker.", r2["sourceText"])
            self.assertEqual(r2["translatedText"], "")
        finally:
            srv.shutdown()
            srv.server_close()
            if orig_pymupdf is not None:
                sys.modules["pymupdf"] = orig_pymupdf
            elif "pymupdf" in sys.modules and getattr(sys.modules["pymupdf"], "__file__", None) is None:
                sys.modules.pop("pymupdf", None)


if __name__ == "__main__":
    unittest.main()
