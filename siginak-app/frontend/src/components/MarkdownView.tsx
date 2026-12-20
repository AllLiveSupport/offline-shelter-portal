import { useState, type ReactNode } from 'react';
import { ChevronDown, ChevronRight, FileText, Sparkles } from 'lucide-react';

function parseInline(text: string, onOpenPdf?: (file: string, page: number) => void): ReactNode[] {
  const nodes: ReactNode[] = [];
  // Match `[Dosya.pdf, s.12]`, `**bold**`, `*italic*`, `` `code` ``
  const re = /(\[[^\]]+?\.pdf[^\]]*?\]|\*\*[^*\n]+?\*\*|\*[^*\n]+?\*|`[^`\n]+?`)/gi;
  let last = 0;
  let m: RegExpExecArray | null;
  let k = 0;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) {
      nodes.push(text.slice(last, m.index));
    }
    const tok = m[0];
    if (tok.startsWith('**') && tok.endsWith('**')) {
      nodes.push(
        <strong key={k++} className="font-semibold text-[#f8fafc]">
          {tok.slice(2, -2)}
        </strong>
      );
    } else if (tok.startsWith('*') && tok.endsWith('*')) {
      nodes.push(
        <em key={k++} className="italic text-[#cbd5e1]">
          {tok.slice(1, -1)}
        </em>
      );
    } else if (tok.startsWith('`') && tok.endsWith('`')) {
      nodes.push(
        <code key={k++} className="rounded bg-[#162036] px-1.5 py-0.5 font-mono text-[11px] text-[#7bd0ff] border border-[#334155]/70">
          {tok.slice(1, -1)}
        </code>
      );
    } else if (tok.startsWith('[') && tok.endsWith(']')) {
      const innerRaw = tok.slice(1, -1);
      const inner = innerRaw.replace(/^(?:03_PDF_KITAP[^/]*\/)+/i, '').split('/').pop() || innerRaw;
      const fm = innerRaw.match(/([^\s,\]]+\.pdf)/i);
      const pm = innerRaw.match(/(?:s|p|sayfa|page)\.?\s*(\d+)/i);
      const pdfFile = fm ? fm[1] : '';
      const pdfPage = pm ? Math.max(1, parseInt(pm[1], 10)) : 1;
      nodes.push(
        onOpenPdf && pdfFile ? (
          <button
            key={k++}
            type="button"
            onClick={() => onOpenPdf(pdfFile, pdfPage)}
            className="inline-flex items-center gap-1 rounded bg-[#0c1e36] border border-[#38bdf8]/50 px-1.5 py-0.5 font-mono text-[10px] text-[#7bd0ff] mx-0.5 align-baseline hover:bg-[#38bdf8]/20 hover:border-[#f59e0b]"
          >
            <FileText className="h-2.5 w-2.5 shrink-0" />
            <span>{inner}</span>
          </button>
        ) : (
          <span
            key={k++}
            className="inline-flex items-center gap-1 rounded bg-[#0c1e36] border border-[#38bdf8]/40 px-1.5 py-0.5 font-mono text-[10px] text-[#7bd0ff] mx-0.5 align-baseline"
          >
            <FileText className="h-2.5 w-2.5 shrink-0" />
            <span>{inner}</span>
          </span>
        )
      );
    }
    last = m.index + tok.length;
  }
  if (last < text.length) {
    nodes.push(text.slice(last));
  }
  return nodes;
}

export function MarkdownView({
  content,
  lang = 'tr',
  onOpenPdf,
}: {
  content: string;
  lang?: 'tr' | 'en';
  onOpenPdf?: (file: string, page: number) => void;
}) {
  const [showThink, setShowThink] = useState(false);

  // Separate closed or unclosed <think>...</think>
  let cleanText = content || '';
  const thinkParts: string[] = [];
  cleanText = cleanText.replace(/<think>([\s\S]*?)<\/think>/g, (_, body) => {
    if (body.trim()) thinkParts.push(body.trim());
    return '';
  });
  let isThinkingStreaming = false;
  const openIdx = cleanText.indexOf('<think>');
  if (openIdx !== -1) {
    isThinkingStreaming = true;
    const partialThink = cleanText.slice(openIdx + 7).trim();
    if (partialThink) thinkParts.push(partialThink);
    cleanText = cleanText.slice(0, openIdx);
  }
  cleanText = cleanText.trim();

  const lines = cleanText.split(/\r?\n/);
  const blocks: ReactNode[] = [];
  let i = 0;
  let bk = 0;

  while (i < lines.length) {
    const ln = lines[i];
    const tr = ln.trim();

    if (!tr) {
      i++;
      continue;
    }

    // Fenced code block
    if (tr.startsWith('```')) {
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i++;
      }
      i++;
      blocks.push(
        <pre key={bk++} className="my-2 overflow-x-auto rounded-lg border border-[#334155] bg-[#060a14] p-3 font-mono text-xs text-[#7bd0ff]">
          {codeLines.join('\n')}
        </pre>
      );
      continue;
    }

    // GFM Table detection (pipe line followed by |---| separator)
    if (tr.startsWith('|') && i + 1 < lines.length && /^\|\s*[-:]+/.test(lines[i + 1].trim())) {
      const splitRow = (row: string) =>
        row
          .trim()
          .replace(/^\|/, '')
          .replace(/\|$/, '')
          .split('|')
          .map((c) => c.trim());
      const headers = splitRow(tr);
      i += 2; // skip header + separator
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().startsWith('|')) {
        rows.push(splitRow(lines[i]));
        i++;
      }
      blocks.push(
        <div key={bk++} className="my-3 overflow-x-auto rounded-lg border border-[#334155] bg-[#080d1a]">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-[#334155] bg-[#131d33] text-[#ffc174]">
                {headers.map((h, hi) => (
                  <th key={hi} className="px-3 py-2 font-bold">{parseInline(h, onOpenPdf)}</th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-[#1e293b]">
              {rows.map((r, ri) => (
                <tr key={ri} className="hover:bg-[#11192d]/80 align-top">
                  {headers.map((_, ci) => (
                    <td key={ci} className="px-3 py-2 text-[#e2e8f0] break-words leading-relaxed">
                      {parseInline(r[ci] || '', onOpenPdf)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
      continue;
    }

    // Headings
    const hm = tr.match(/^(#{1,4})\s+(.+)$/);
    if (hm) {
      const lvl = hm[1].length;
      const cls =
        lvl === 1
          ? 'text-base font-bold text-[#f59e0b] border-b border-[#334155]/70 pb-1 mt-3 mb-2'
          : lvl === 2
            ? 'text-sm font-bold text-[#ffc174] mt-3 mb-1.5'
            : 'text-xs font-bold uppercase tracking-wider text-[#7bd0ff] mt-2.5 mb-1';
      blocks.push(<div key={bk++} className={cls}>{parseInline(hm[2], onOpenPdf)}</div>);
      i++;
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,})$/.test(tr)) {
      blocks.push(<hr key={bk++} className="my-3 border-[#1e293b]" />);
      i++;
      continue;
    }

    // Blockquote / Critical warning box
    if (tr.startsWith('>')) {
      const qLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        qLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i++;
      }
      const joined = qLines.join(' ');
      const isCrit = /uyarı|kritik|asla|tehlike|yasak|warning|critical|never|danger/i.test(joined);
      blocks.push(
        <div
          key={bk++}
          className={`my-2 rounded-lg border-l-4 px-3 py-2 text-xs leading-relaxed ${
            isCrit
              ? 'border-[#ef4444] bg-[#7f1d1d]/25 text-[#fecaca]'
              : 'border-[#38bdf8] bg-[#0c1e36]/60 text-[#bae6fd]'
          }`}
        >
          {parseInline(joined, onOpenPdf)}
        </div>
      );
      continue;
    }

    // Unordered list
    if (/^[-*•]\s+/.test(tr)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*•]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*•]\s+/, ''));
        i++;
      }
      blocks.push(
        <ul key={bk++} className="my-2 space-y-1.5 pl-4 list-disc marker:text-[#f59e0b]">
          {items.map((it, idx) => (
            <li key={idx} className="text-[13px] leading-relaxed text-[#e2e8f0]">{parseInline(it, onOpenPdf)}</li>
          ))}
        </ul>
      );
      continue;
    }

    // Numbered list
    if (/^\d+[.)]\s+/.test(tr)) {
      const items: { num: string; txt: string }[] = [];
      while (i < lines.length && /^\d+[.)]\s+/.test(lines[i].trim())) {
        const m = lines[i].trim().match(/^(\d+)[.)]\s+(.+)$/);
        if (m) items.push({ num: m[1], txt: m[2] });
        i++;
      }
      blocks.push(
        <div key={bk++} className="my-2 space-y-2">
          {items.map((it, idx) => (
            <div key={idx} className="flex items-start gap-2.5 rounded-md bg-[#0d1424]/70 border border-[#1e293b]/80 px-3 py-2">
              <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#f59e0b]/20 font-mono text-[11px] font-bold text-[#ffc174] border border-[#f59e0b]/40">
                {it.num}
              </span>
              <div className="text-[13px] leading-relaxed text-[#e2e8f0] break-words min-w-0 flex-1">
                {parseInline(it.txt, onOpenPdf)}
              </div>
            </div>
          ))}
        </div>
      );
      continue;
    }

    // Paragraph
    const pLines: string[] = [tr];
    i++;
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !/^(#{1,4}\s|```|\|\s|[-*•]\s|\d+[.)]\s|>|-{3,}$)/.test(lines[i].trim())
    ) {
      pLines.push(lines[i].trim());
      i++;
    }
    blocks.push(
      <p key={bk++} className="my-1.5 text-[13px] leading-relaxed text-[#e2e8f0] break-words">
        {parseInline(pLines.join(' '), onOpenPdf)}
      </p>
    );
  }

  return (
    <div className="space-y-1.5 break-words">
      {(thinkParts.length > 0 || isThinkingStreaming) && (
        <div className="mb-2 rounded border border-[#334155] bg-[#090e1c]">
          <button
            onClick={() => setShowThink((v) => !v)}
            className="flex w-full items-center gap-1.5 px-2.5 py-1.5 text-[11px] font-mono text-[#94a3b8] hover:text-[#cbd5e1]"
          >
            {showThink ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
            <Sparkles className="h-3 w-3 text-[#f59e0b]" />
            <span>
              {isThinkingStreaming
                ? (lang === 'en' ? 'Reasoning...' : 'Model analiz ediyor...')
                : (lang === 'en' ? 'Reasoning Steps' : 'Model Düşünce Özeti')}
            </span>
          </button>
          {showThink && thinkParts.length > 0 && (
            <div className="border-t border-[#1e293b] px-3 py-2 font-mono text-[11px] text-[#94a3b8] whitespace-pre-wrap">
              {thinkParts.join('\n\n')}
            </div>
          )}
        </div>
      )}
      {blocks.length > 0 ? blocks : (
        isThinkingStreaming ? (
          <div className="font-mono text-xs text-[#7bd0ff] animate-pulse">
            {lang === 'en' ? 'Generating structured response...' : 'Yapılandırılmış yanıt oluşturuluyor...'}
          </div>
        ) : null
      )}
    </div>
  );
}

