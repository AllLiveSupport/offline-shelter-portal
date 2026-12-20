import { useState } from 'react';
import { ExternalLink, RefreshCw, ShieldCheck, Wrench } from 'lucide-react';
import { useLang } from '../i18n';

export function ItToolsPage() {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [reloadKey, setReloadKey] = useState(0);

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] px-4 py-2.5">
        <div className="flex items-center gap-2.5">
          <div className="rounded border border-[#10b981]/40 bg-[#10b981]/15 p-1.5">
            <Wrench className="h-4 w-4 text-[#56e5a9]" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-bold text-[#f8fafc]">
                {isEn ? 'IT-Tools Offline Utility Suite (80+ Tools)' : 'IT-Tools Çevrimdışı Teknik Araç Kutusu (80+ Araç)'}
              </h2>
              <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-1.5 py-0.5 font-mono text-[10px] text-[#56e5a9]">
                <ShieldCheck className="inline h-3 w-3 mr-0.5" />0 HTTP/CDN
              </span>
            </div>
            <p className="text-[11px] text-[#94a3b8]">
              {isEn
                ? 'JSON/YAML/CSV, Base64/Hex, SHA-256/HMAC/RSA/AES, IPv4 CIDR subnetting, Regex, QR/Barcode & IEEE calculators — embedded in binary.'
                : 'JSON/YAML/CSV, Base64/Hex, SHA-256/HMAC/RSA/AES, IPv4 alt-ağ/CIDR, Regex, QR/Barkod ve birim hesaplayıcılar — ikili içine gömülü.'}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => setReloadKey((k) => k + 1)}
            className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs font-semibold text-[#cbd5e1] hover:border-[#38bdf8]"
          >
            <RefreshCw className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Reset View' : 'Görünümü Sıfırla'}
          </button>
          <a
            href="/it-tools/"
            target="_blank"
            rel="noreferrer"
            className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 text-xs font-bold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
          >
            <ExternalLink className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Open Fullscreen Tab' : 'Tam Sekmede Aç'}
          </a>
        </div>
      </div>

      <div className="overflow-hidden rounded-lg border border-[#334155] bg-[#0b1120]">
        <iframe
          key={reloadKey}
          src="/it-tools/"
          title="IT-Tools Offline"
          className="h-[calc(100vh-190px)] min-h-[560px] w-full border-0 bg-white"
          sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-popups"
        />
      </div>
    </div>
  );
}

