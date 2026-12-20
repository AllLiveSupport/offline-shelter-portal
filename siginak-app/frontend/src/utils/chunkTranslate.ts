export interface TranslateChunkPiece {
  text: string;
  joiner: string;
}

export interface ChunkTranslateProgress {
  doneChunks: number;
  totalChunks: number;
  translatedSoFar: string;
  sourceLang?: string;
  targetLang?: string;
  engine?: string;
}

export interface ChunkTranslateOptions {
  text: string;
  source: string;
  target: string;
  maxChunkChars?: number;
  signal?: AbortSignal;
  onProgress?: (info: ChunkTranslateProgress) => void;
}

export interface ChunkTranslateResult {
  translatedText: string;
  sourceLang: string;
  targetLang: string;
  engine: string;
  chunks: number;
}

function splitLongParagraph(para: string, maxChars: number): { text: string; joiner: string }[] {
  const clean = para.trim();
  if (!clean) return [];
  if (clean.length <= maxChars) return [{ text: clean, joiner: '' }];

  const units = clean.split(/(?<=[.!?؟。…])\s+|\r?\n+/);
  const out: { text: string; joiner: string }[] = [];
  let buf = '';

  const flushBuf = () => {
    if (buf) {
      out.push({ text: buf, joiner: out.length === 0 ? '' : ' ' });
      buf = '';
    }
  };

  for (const rawUnit of units) {
    const unit = rawUnit.trim();
    if (!unit) continue;
    if (unit.length <= maxChars) {
      if (buf && buf.length + 1 + unit.length > maxChars) {
        flushBuf();
      }
      buf = buf ? `${buf} ${unit}` : unit;
      continue;
    }

    flushBuf();
    const words = unit.split(/\s+/);
    for (const w of words) {
      if (!w) continue;
      if (w.length > maxChars) {
        flushBuf();
        let i = 0;
        while (i < w.length) {
          let end = Math.min(i + maxChars, w.length);
          if (end < w.length) {
            const c = w.charCodeAt(end - 1);
            if (c >= 0xd800 && c <= 0xdbff) end = Math.max(i + 1, end - 1);
          }
          out.push({ text: w.slice(i, end), joiner: out.length === 0 ? '' : ' ' });
          i = end;
        }
        continue;
      }
      if (buf && buf.length + 1 + w.length > maxChars) {
        flushBuf();
      }
      buf = buf ? `${buf} ${w}` : w;
    }
  }
  flushBuf();
  return out;
}

/**
 * Splits long multi-paragraph text into ordered request chunks without exceeding maxChunkChars,
 * preserving original paragraph ("\n\n") and sentence boundaries.
 */
export function splitTextIntoTranslateChunks(text: string, maxChunkChars = 2400): TranslateChunkPiece[] {
  const normalized = (text || '').replace(/\r\n/g, '\n').trim();
  if (!normalized) return [];
  const cap = Math.max(400, maxChunkChars);
  if (normalized.length <= cap) {
    return [{ text: normalized, joiner: '' }];
  }

  const paras = normalized.split(/\n{2,}/).map((p) => p.trim()).filter(Boolean);
  const chunks: TranslateChunkPiece[] = [];
  let buf = '';
  let bufHasPriorPara = false;

  const pushBuf = () => {
    if (!buf) return;
    chunks.push({ text: buf, joiner: chunks.length === 0 ? '' : '\n\n' });
    buf = '';
    bufHasPriorPara = true;
  };

  for (const para of paras) {
    if (para.length > cap) {
      pushBuf();
      const subParts = splitLongParagraph(para, cap);
      for (let idx = 0; idx < subParts.length; idx++) {
        const sp = subParts[idx];
        const j = chunks.length === 0 ? '' : idx === 0 ? '\n\n' : sp.joiner;
        chunks.push({ text: sp.text, joiner: j });
      }
      bufHasPriorPara = true;
      continue;
    }
    if (buf && buf.length + 2 + para.length > cap) {
      pushBuf();
    }
    buf = buf ? `${buf}\n\n${para}` : para;
    if (!bufHasPriorPara && chunks.length === 0) {
      bufHasPriorPara = false;
    }
  }
  pushBuf();
  return chunks;
}

/**
 * Translates arbitrarily long text cleanly via sequential /api/translate/translate chunks,
 * streaming intermediate progress and pinning auto-detected source language across chunks.
 */
export async function translateTextChunked(opts: ChunkTranslateOptions): Promise<ChunkTranslateResult> {
  const chunks = splitTextIntoTranslateChunks(opts.text, opts.maxChunkChars ?? 2400);
  if (chunks.length === 0) {
    return {
      translatedText: '',
      sourceLang: opts.source,
      targetLang: opts.target,
      engine: 'ctranslate2',
      chunks: 0,
    };
  }

  let resolvedSrc = opts.source;
  let resolvedTgt = opts.target;
  let engine = 'ctranslate2';
  let combined = '';

  for (let i = 0; i < chunks.length; i++) {
    if (opts.signal?.aborted) {
      throw new DOMException('Aborted', 'AbortError');
    }
    const piece = chunks[i];
    const reqSrc = i > 0 && opts.source === 'auto' && resolvedSrc && resolvedSrc !== 'auto'
      ? resolvedSrc
      : opts.source;

    const r = await fetch('/api/translate/translate', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      signal: opts.signal,
      body: JSON.stringify({
        q: piece.text,
        source: reqSrc,
        target: resolvedTgt,
      }),
    });
    const j = await r.json().catch(() => ({} as any));
    if (!r.ok || j?.error) {
      throw new Error(String(j?.error || `HTTP ${r.status}`));
    }

    if (i === 0 && j?.source) resolvedSrc = String(j.source);
    if (j?.target) resolvedTgt = String(j.target);
    if (j?.engine) engine = String(j.engine);

    const pieceOut = String(j?.translatedText || '');
    combined = combined ? `${combined}${piece.joiner}${pieceOut}` : pieceOut;

    opts.onProgress?.({
      doneChunks: i + 1,
      totalChunks: chunks.length,
      translatedSoFar: combined,
      sourceLang: resolvedSrc,
      targetLang: resolvedTgt,
      engine,
    });
  }

  return {
    translatedText: combined,
    sourceLang: resolvedSrc,
    targetLang: resolvedTgt,
    engine,
    chunks: chunks.length,
  };
}

/** Converts a binary Uint8Array into base64 without O(N^2) string concatenation. */
export function uint8ToBase64(bytes: Uint8Array): string {
  const CHUNK = 0x8000;
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += CHUNK) {
    parts.push(String.fromCharCode(...bytes.subarray(i, Math.min(i + CHUNK, bytes.length))));
  }
  return btoa(parts.join(''));
}

