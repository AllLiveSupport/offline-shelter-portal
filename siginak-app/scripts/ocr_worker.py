#!/usr/bin/env python3
"""
SIĞINAK PORTAL — Offline Cross-Platform Multi-Core PDF OCR Worker
Uses built-in PyMuPDF (MuPDF + Tesseract C++) with ProcessPoolExecutor.
Works identically on Linux and Windows (portable embeddable Python 3.12) zero-dependency.
"""
import argparse
import concurrent.futures
import json
import os
import shutil
import sys
import time
from pathlib import Path

try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass


def emit(obj: dict):
    print(json.dumps(obj, ensure_ascii=False), flush=True)


def list_tess_langs(tessdir: str) -> list[str]:
    out = []
    p = Path(tessdir)
    if p.is_dir():
        for f in sorted(p.glob("*.traineddata")):
            stem = f.stem
            if stem and stem != "osd":
                out.append(stem)
    return out


LANG_ALIASES = {
    "tr": "tur", "turkish": "tur", "türkçe": "tur",
    "en": "eng", "english": "eng",
    "de": "deu", "ger": "deu",
    "fr": "fra", "fre": "fra",
    "ru": "rus", "russian": "rus",
    "ar": "ara", "arabic": "ara",
    "fa": "fas", "per": "fas", "persian": "fas",
    "es": "spa", "spanish": "spa",
    "uk": "ukr", "ukraine": "ukr", "ukrainian": "ukr",
}


def normalize_langs(lang: str, tessdir: str) -> str:
    installed = set(list_tess_langs(tessdir))
    raw_parts = [s.strip().lower() for s in lang.replace(",", "+").split("+") if s.strip()]
    parts = [LANG_ALIASES.get(p, p) for p in raw_parts]
    if installed:
        valid = [p for p in parts if p in installed]
        if valid:
            return "+".join(dict.fromkeys(valid))
        if "eng" in installed:
            return "eng"
        if "tur" in installed:
            return "tur"
        return next(iter(sorted(installed)))
    return "+".join(dict.fromkeys(parts)) if parts else "eng"


_WORKER_DOC_CACHE: dict = {}


def _get_worker_doc(pdf_path: str):
    import pymupdf as fitz

    doc = _WORKER_DOC_CACHE.get(pdf_path)
    if doc is None:
        if len(_WORKER_DOC_CACHE) >= 2:
            for d in _WORKER_DOC_CACHE.values():
                try:
                    d.close()
                except Exception:
                    pass
            _WORKER_DOC_CACHE.clear()
        doc = fitz.open(pdf_path)
        _WORKER_DOC_CACHE[pdf_path] = doc
    return doc


def _estimate_skew_angle(pg) -> float:
    """Fast projection-profile skew estimator (-5..+5 deg) using NumPy when available."""
    try:
        import numpy as np
        import pymupdf as fitz

        pix = pg.get_pixmap(dpi=96, colorspace=fitz.csGRAY, alpha=False)
        arr = np.frombuffer(pix.samples, dtype=np.uint8).reshape(pix.height, pix.width)
        h, w = arr.shape
        if h < 120 or w < 120:
            return 0.0
        # Subsample and binarize text ink
        step = max(1, min(h, w) // 360)
        sub = (arr[::step, ::step] < 190).astype(np.float32)
        if float(sub.mean()) < 0.004:
            return 0.0
        sh, sw = sub.shape
        ys, xs = np.nonzero(sub)
        if len(ys) < 120:
            return 0.0
        cx, cy = sw * 0.5, sh * 0.5
        dx = xs.astype(np.float32) - cx
        dy = ys.astype(np.float32) - cy
        best_ang = 0.0
        best_var = -1.0
        for deg in (-5.0, -3.5, -2.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 5.0):
            rad = np.deg2rad(deg)
            ry = np.round(-dx * np.sin(rad) + dy * np.cos(rad) + cy).astype(np.int32)
            mask = (ry >= 0) & (ry < sh)
            hist = np.bincount(ry[mask], minlength=sh)
            v = float(np.var(hist))
            if v > best_var:
                best_var = v
                best_ang = deg
        return best_ang if abs(best_ang) >= 0.5 else 0.0
    except Exception:
        return 0.0


def ocr_single_page_worker(task: tuple[str, int, str, int, str, bool]) -> dict:
    """
    Runs in an isolated worker process (required because MuPDF/Leptonica is non-reentrant
    across threads in a single process). Returns line-level boxes & clean text so the
    coordinator stamps a baseline-aligned invisible text layer onto the original PDF.
    """
    pdf_path, page_idx, lang, dpi, tessdir, deskew = task
    import pymupdf as fitz

    t0 = time.time()
    doc = _get_worker_doc(pdf_path)
    pg = doc[page_idx]
    rot = int(getattr(pg, "rotation", 0) or 0)
    if rot:
        try:
            pg.remove_rotation()
        except Exception:
            pass
    rect = tuple(pg.rect)
    ocr_pg = pg
    tmp_doc = None
    skew = _estimate_skew_angle(pg) if deskew else 0.0
    if deskew and abs(skew) >= 0.5:
        try:
            tmp_doc = fitz.open()
            tpg = tmp_doc.new_page(width=pg.rect.width, height=pg.rect.height)
            tpg.show_pdf_page(tpg.rect, doc, page_idx, rotate=-skew)
            ocr_pg = tpg
        except Exception:
            if tmp_doc is not None:
                try:
                    tmp_doc.close()
                except Exception:
                    pass
                tmp_doc = None
            ocr_pg = pg

    tp = ocr_pg.get_textpage_ocr(
        flags=0,
        language=lang,
        dpi=int(dpi),
        full=True,
        tessdata=tessdir if tessdir else None,
    )
    d = ocr_pg.get_text("dict", textpage=tp)
    if tmp_doc is not None:
        tmp_doc.close()
    lines_out = []
    plain_lines = []
    for blk in d.get("blocks", []):
        for ln in blk.get("lines", []):
            spans = [sp for sp in ln.get("spans", []) if sp.get("text", "").strip()]
            if not spans:
                continue
            line_str = " ".join(" ".join(sp["text"].split()) for sp in spans)
            if not line_str:
                continue
            lx0, ly0, lx1, ly1 = ln["bbox"]
            lines_out.append((float(lx0), float(ly0), float(lx1), float(ly1), line_str))
            plain_lines.append(line_str)
    text = "\n".join(plain_lines)
    return {
        "page": page_idx,
        "rot": rot,
        "rect": rect,
        "lines": lines_out,
        "text": text,
        "chars": len(text.strip()),
        "ms": int((time.time() - t0) * 1000),
    }


def apply_overlay_to_page(pg, res: dict, font):
    import pymupdf as fitz

    if res.get("rot") and getattr(pg, "rotation", 0):
        try:
            pg.remove_rotation()
        except Exception:
            pass
    lines = res.get("lines") or []
    if not lines:
        return
    tw = fitz.TextWriter(pg.rect)
    for lx0, ly0, lx1, ly1, line_str in lines:
        lh = max(5.0, ly1 - ly0)
        y_base = ly1 - lh * 0.16
        fs = max(4.0, lh * 0.85)
        try:
            nat_w = max(1.0, font.text_length(line_str, fontsize=fs))
            target_w = max(4.0, lx1 - lx0)
            fs_adj = max(3.5, min(lh * 1.15, fs * (target_w / nat_w)))
            tw.append((lx0, y_base), line_str, font=font, fontsize=fs_adj)
        except Exception:
            continue
    tw.write_text(pg, render_mode=3)


def cmd_info(args):
    import pymupdf as fitz

    langs = list_tess_langs(args.tessdata)
    emit(
        {
            "ok": True,
            "pymupdf_version": getattr(fitz, "__version__", "unknown"),
            "langs": langs,
            "cpus": max(1, os.cpu_count() or 4),
        }
    )


def cmd_page(args):
    import pymupdf as fitz

    tessdir = args.tessdata
    lang = normalize_langs(args.lang, tessdir)
    doc = fitz.open(args.pdf)
    total = len(doc)
    if total == 0:
        doc.close()
        emit({"ok": False, "error": "PDF bos (0 sayfa)"})
        return
    page_num = max(1, min(args.page, total))
    pg = doc[page_num - 1]
    existing_txt = pg.get_text("text").strip()
    doc.close()

    if len(existing_txt) >= 30 and not args.force:
        emit(
            {
                "ok": True,
                "page": page_num,
                "pages": total,
                "text": existing_txt,
                "existing_chars": len(existing_txt),
                "ocr_used": False,
                "elapsed_ms": 0,
            }
        )
        return

    res = ocr_single_page_worker((args.pdf, page_num - 1, lang, args.dpi, tessdir, False))
    emit(
        {
            "ok": True,
            "page": page_num,
            "pages": total,
            "text": res["text"],
            "existing_chars": len(existing_txt),
            "ocr_used": True,
            "elapsed_ms": res["ms"],
            "lang": lang,
        }
    )


def cmd_scan_candidates(args):
    import pymupdf as fitz

    usb_root = Path(args.usb_root).resolve() if args.usb_root else None
    results = []
    existing_paths_lower = set()
    all_pdfs: list[Path] = []
    for root_str in args.roots:
        rpath = Path(root_str)
        if not rpath.is_dir():
            continue
        for fp in sorted(rpath.rglob("*.pdf")):
            if not fp.is_file():
                continue
            low = str(fp).lower()
            existing_paths_lower.add(low)
            all_pdfs.append(fp)

    for fp in all_pdfs:
        stem_lower = fp.stem.lower()
        if stem_lower.endswith("_ocr") or fp.name.endswith(".ocr_tmp.pdf"):
            continue
        ocr_sibling = str(fp.with_name(f"{fp.stem}_OCR.pdf")).lower()
        has_ocr_copy = ocr_sibling in existing_paths_lower
        try:
            doc = fitz.open(str(fp))
            n = len(doc)
            if n == 0:
                doc.close()
                continue
            sample_count = min(n, 10)
            sample_indices = sorted({min(n - 1, (i * max(1, n - 1)) // max(1, sample_count - 1)) for i in range(sample_count)})
            sample_chars = 0
            text_pages = 0
            for idx in sample_indices:
                txt = doc[idx].get_text("text").strip()
                c = len(txt)
                sample_chars += c
                if c >= 25:
                    text_pages += 1
            doc.close()
            avg_chars = sample_chars // max(1, len(sample_indices))
            needs_ocr = avg_chars < 25
            partial = (not needs_ocr) and (text_pages < len(sample_indices))
            if usb_root:
                try:
                    rel = str(fp.resolve().relative_to(usb_root)).replace("\\", "/")
                except Exception:
                    rel = str(fp).replace("\\", "/")
            else:
                rel = str(fp).replace("\\", "/")
            results.append(
                {
                    "path": rel,
                    "name": fp.name,
                    "category": fp.parent.name,
                    "size": fp.stat().st_size,
                    "pages": n,
                    "avg_chars": avg_chars,
                    "needs_ocr": needs_ocr,
                    "partial_ocr": partial,
                    "has_ocr_copy": has_ocr_copy,
                }
            )
        except Exception:
            continue

    emit({"ok": True, "items": results})


def cmd_ocr_pdf(args):
    import pymupdf as fitz

    if getattr(args, "low_priority", False):
        try:
            if hasattr(os, "nice"):
                os.nice(10)
            elif os.name == "nt":
                import ctypes
                ctypes.windll.kernel32.SetPriorityClass(ctypes.windll.kernel32.GetCurrentProcess(), 0x00004000)
        except Exception:
            pass

    in_path = Path(args.input)
    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = out_path.with_name(f".{out_path.stem}.ocr_tmp.pdf")
    tmp_img_pdf = None

    tessdir = args.tessdata
    lang = normalize_langs(args.lang, tessdir)
    jobs = max(1, min(int(args.jobs), os.cpu_count() or 4, 12))

    src_for_ocr = in_path
    if in_path.suffix.lower() in (".jpg", ".jpeg", ".png", ".bmp", ".webp", ".tif", ".tiff"):
        img_doc = fitz.open(str(in_path))
        pdf_bytes = img_doc.convert_to_pdf()
        img_doc.close()
        tmp_img_pdf = out_path.with_name(f".{out_path.stem}.img_src.pdf")
        tmp_img_pdf.write_bytes(pdf_bytes)
        src_for_ocr = tmp_img_pdf

    doc = fitz.open(str(src_for_ocr))
    total = len(doc)
    if total == 0:
        doc.close()
        if tmp_img_pdf is not None:
            tmp_img_pdf.unlink(missing_ok=True)
        emit({"type": "error", "error": "PDF dosyasi 0 sayfa iceriyor"})
        return

    todo_indices = []
    skipped = 0
    for idx in range(total):
        existing = doc[idx].get_text("text").strip()
        if len(existing) >= 25 and not args.force:
            skipped += 1
        else:
            todo_indices.append(idx)

    done = skipped
    ocr_done = 0
    chars_total = 0
    t_start = time.time()
    emit(
        {
            "type": "progress",
            "done": done,
            "total": total,
            "ocr_pages": 0,
            "skipped_pages": skipped,
            "chars": 0,
            "lang": lang,
        }
    )

    if not todo_indices:
        # All pages already contain searchable text: copy fast without expensive garbage=4 rewrite
        doc.close()
        if str(src_for_ocr) != str(out_path):
            shutil.copy2(src_for_ocr, tmp_path)
            try:
                os.replace(tmp_path, out_path)
            except OSError:
                shutil.copy2(tmp_path, out_path)
                tmp_path.unlink(missing_ok=True)
        if tmp_img_pdf is not None:
            tmp_img_pdf.unlink(missing_ok=True)
        emit(
            {
                "type": "done",
                "output": str(out_path),
                "total": total,
                "ocr_pages": 0,
                "skipped_pages": skipped,
                "chars": 0,
                "elapsed_ms": int((time.time() - t_start) * 1000),
            }
        )
        return

    font = fitz.Font("helv")
    tasks = [(str(src_for_ocr), idx, lang, int(args.dpi), tessdir, bool(args.deskew)) for idx in todo_indices]
    failed_pages = 0

    try:
        if jobs == 1 or len(tasks) == 1:
            for t in tasks:
                try:
                    res = ocr_single_page_worker(t)
                    apply_overlay_to_page(doc[res["page"]], res, font)
                    ocr_done += 1
                    chars_total += res["chars"]
                except Exception as pe:
                    failed_pages += 1
                    emit({"type": "warn", "page": t[1] + 1, "error": str(pe)})
                done += 1
                emit(
                    {
                        "type": "progress",
                        "done": done,
                        "total": total,
                        "ocr_pages": ocr_done,
                        "skipped_pages": skipped,
                        "chars": chars_total,
                    }
                )
        else:
            batch_size = max(jobs * 2, 4)
            with concurrent.futures.ProcessPoolExecutor(max_workers=jobs) as ex:
                for start in range(0, len(tasks), batch_size):
                    chunk = tasks[start : start + batch_size]
                    futs = {ex.submit(ocr_single_page_worker, t): t[1] for t in chunk}
                    for fut in concurrent.futures.as_completed(futs):
                        pg_idx = futs[fut]
                        try:
                            res = fut.result()
                            apply_overlay_to_page(doc[res["page"]], res, font)
                            ocr_done += 1
                            chars_total += res["chars"]
                        except Exception as pe:
                            failed_pages += 1
                            emit({"type": "warn", "page": pg_idx + 1, "error": str(pe)})
                        done += 1
                        emit(
                            {
                                "type": "progress",
                                "done": done,
                                "total": total,
                                "ocr_pages": ocr_done,
                                "skipped_pages": skipped,
                                "chars": chars_total,
                            }
                        )

        if ocr_done == 0 and failed_pages > 0:
            raise RuntimeError(f"Tüm sayfalar OCR sırasında hata verdi ({failed_pages} sayfa)")

        doc.save(str(tmp_path), garbage=4, deflate=True)
        doc.close()

        # Verify output integrity before atomic replace
        vdoc = fitz.open(str(tmp_path))
        vpages = len(vdoc)
        vdoc.close()
        if vpages != total:
            raise RuntimeError(f"Sayfa sayisi uyusmazligi: {vpages} != {total}")

        try:
            os.replace(tmp_path, out_path)
        except OSError:
            shutil.copy2(tmp_path, out_path)
            tmp_path.unlink(missing_ok=True)

        emit(
            {
                "type": "done",
                "output": str(out_path),
                "total": total,
                "ocr_pages": ocr_done,
                "skipped_pages": skipped,
                "chars": chars_total,
                "elapsed_ms": int((time.time() - t_start) * 1000),
            }
        )
    except Exception as e:
        try:
            doc.close()
        except Exception:
            pass
        try:
            tmp_path.unlink(missing_ok=True)
        except Exception:
            pass
        emit({"type": "error", "error": str(e)})
        sys.exit(1)
    finally:
        if tmp_img_pdf is not None:
            try:
                tmp_img_pdf.unlink(missing_ok=True)
            except Exception:
                pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cmd", required=True, choices=["info", "page", "scan-candidates", "ocr-pdf"])
    ap.add_argument("--tessdata", default="")
    ap.add_argument("--pdf", default="")
    ap.add_argument("--page", type=int, default=1)
    ap.add_argument("--lang", default="tur+eng")
    ap.add_argument("--dpi", type=int, default=200)
    ap.add_argument("--force", action="store_true")
    ap.add_argument("--deskew", action="store_true")
    ap.add_argument("--low-priority", action="store_true")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--input", default="")
    ap.add_argument("--output", default="")
    ap.add_argument("--usb-root", default="")
    ap.add_argument("--roots", nargs="*", default=[])
    args = ap.parse_args()

    if args.cmd == "info":
        cmd_info(args)
    elif args.cmd == "page":
        cmd_page(args)
    elif args.cmd == "scan-candidates":
        cmd_scan_candidates(args)
    elif args.cmd == "ocr-pdf":
        cmd_ocr_pdf(args)


if __name__ == "__main__":
    main()

