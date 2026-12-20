import { useState } from 'react';
import { Eye, Lock } from 'lucide-react';
import { useA11y, type FontScaleMode } from '../accessibility';
import type { SystemSnapshot } from '../types';

export function A11yKioskPanel({
  snap,
  isEn,
  onRefresh,
}: {
  snap: SystemSnapshot;
  isEn: boolean;
  onRefresh: () => void;
}) {
  const a11y = useA11y();
  const [kioskPin, setKioskPin] = useState('');
  const [kioskErr, setKioskErr] = useState('');
  const [kioskMsg, setKioskMsg] = useState('');

  const activateKiosk = async () => {
    setKioskErr('');
    setKioskMsg('');
    if (kioskPin.trim().length < 4) {
      setKioskErr(
        isEn
          ? 'Teacher / admin PIN must be at least 4 characters.'
          : 'Sorumlu / öğretmen çıkış PIN kodu en az 4 karakter olmalı.'
      );
      return;
    }
    const r = await fetch('/api/kiosk/lock', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        pin: kioskPin.trim(),
        font_scale: a11y.fontScale,
        high_contrast: a11y.highContrast,
        tts_assist: a11y.ttsAssist,
      }),
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j?.ok) {
      setKioskPin('');
      setKioskMsg(
        isEn
          ? 'Kiosk Lock enabled! Only Kiwix Library, PDF Reader & Translator stay accessible until unlocked with PIN.'
          : 'Kiosk Kilidi aktif! PIN ile açılana kadar yalnızca Kiwix Ansiklopedi, PDF Kitaplık ve Çeviri erişilebilir olacak.'
      );
      onRefresh();
    } else {
      setKioskErr(j?.error || 'Kiosk error');
    }
  };

  return (
    <div id="a11y-kiosk-section" className="grid grid-cols-1 gap-4 lg:grid-cols-2 text-xs">
      <div className="tactical-panel rounded-xl p-5 space-y-3">
        <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
          <Eye className="h-4 w-4 text-[#f59e0b]" />
          <span>
            {isEn
              ? 'Accessibility (Large Text, High Contrast & Audio Guide)'
              : 'Erişilebilirlik (Büyük Yazı, Yüksek Kontrast & Ekran Okuyucu)'}
          </span>
        </div>
        <p className="text-[#94a3b8] leading-relaxed">
          {isEn
            ? 'Adjust text scale, AAA high contrast colors, and automatic spoken screen announcements across all modules.'
            : 'Tüm sayfalarda yazı boyutunu büyütün, yüksek kontrast (AAA) açın veya ekran geçişlerini sesli dinleyin.'}
        </p>
        <div className="flex flex-wrap gap-2 pt-1">
          {(['normal', 'large', 'xlarge'] as FontScaleMode[]).map((sc) => (
            <button
              key={sc}
              type="button"
              onClick={() => a11y.setFontScale(sc)}
              className={`rounded-lg border px-3.5 py-2 font-bold transition ${
                a11y.fontScale === sc
                  ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'
                  : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'
              }`}
            >
              {sc === 'normal'
                ? (isEn ? 'Normal Text' : 'Normal Yazı')
                : sc === 'large'
                  ? (isEn ? 'Large (18px)' : 'Büyük (18px)')
                  : (isEn ? 'Extra Large (20px)' : 'Çok Büyük (20px)')}
            </button>
          ))}
        </div>
        <div className="space-y-2 pt-2 border-t border-[#1e293b]">
          <label className="flex items-center gap-2.5 cursor-pointer text-[#e2e8f0] rounded-lg border border-[#1e293b] bg-[#0b1120] p-2.5">
            <input
              type="checkbox"
              checked={a11y.highContrast}
              onChange={(e) => a11y.setHighContrast(e.target.checked)}
              className="accent-[#f59e0b]"
            />
            <span>{isEn ? 'AAA High Contrast Mode' : 'Yüksek Kontrast Modu (AAA)'}</span>
          </label>
          <label className="flex items-center gap-2.5 cursor-pointer text-[#e2e8f0] rounded-lg border border-[#1e293b] bg-[#0b1120] p-2.5">
            <input
              type="checkbox"
              checked={a11y.ttsAssist}
              onChange={(e) => a11y.setTtsAssist(e.target.checked)}
              className="accent-[#38bdf8]"
            />
            <span>{isEn ? 'Spoken Page Reader Announcements (Piper TTS)' : 'Ekran Değişimi Sesli Anons (Piper TTS)'}</span>
          </label>
        </div>
      </div>

      <div className="tactical-panel rounded-xl p-5 space-y-3 border-l-4 border-l-[#f59e0b]">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 font-bold text-sm text-[#ffc174]">
            <Lock className="h-4 w-4 text-[#f59e0b]" />
            <span>
              {isEn
                ? 'Shelter / School Kiosk Lock Mode'
                : 'Sığınak / Okul Kiosk Modu (Öğrenci & Ziyaretçi Kilidi)'}
            </span>
          </div>
          {snap.kiosk_enabled && (
            <span className="rounded border border-[#10b981]/50 bg-[#10b981]/15 px-2 py-0.5 font-mono text-[10px] font-bold text-[#56e5a9]">
              {isEn ? 'ACTIVE' : 'AKTİF'}
            </span>
          )}
        </div>
        <p className="text-[#94a3b8] leading-relaxed">
          {isEn
            ? 'Restricts the portal strictly to Kiwix Encyclopedia/TED, PDF Library, and Translation. Settings, downloads, file deletions, and disk switches are enforced-blocked (`423 LOCKED`) until unlocked with your supervisor PIN.'
            : 'Aktif edildiğinde cihaz yalnızca Kiwix Ansiklopedi/TED, PDF Kitaplık ve Çeviri ekranlarını açar; ayarlar, indirme, dosya silme ve disk değiştirme öğretmen/sorumlu PIN kodu girilene dek sunucu tarafından engellenir.'}
        </p>
        <div className="flex flex-wrap gap-2 pt-1">
          <input
            type="password"
            value={kioskPin}
            onChange={(e) => setKioskPin(e.target.value)}
            placeholder={isEn ? 'Set Exit PIN (4-16 chars)' : 'Çıkış PIN Kodu Belirle (4-16 hane)'}
            className="flex-1 min-w-[180px] rounded-lg border border-[#334155] bg-[#0b1120] px-3 py-2 font-mono text-[#f8fafc]"
          />
          <button
            type="button"
            onClick={activateKiosk}
            className="rounded-lg bg-[#f59e0b] px-4 py-2 font-bold text-[#0b1120] hover:bg-[#fbbf24]"
          >
            🔒 {isEn ? 'Enable Kiosk Lock' : 'Kiosk Modunu Kilitle'}
          </button>
        </div>
        {kioskMsg && (
          <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-3 py-2 text-[#56e5a9]">
            {kioskMsg}
          </div>
        )}
        {kioskErr && (
          <div className="rounded border border-[#ef4444]/40 bg-[#ef4444]/10 px-3 py-2 text-[#fca5a5]">
            {kioskErr}
          </div>
        )}
      </div>
    </div>
  );
}

