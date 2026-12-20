import { useEffect, useState } from 'react';
import QRCode from 'qrcode';
import { useLang } from '../i18n';

export function QrCanvas({ value, size = 156 }: { value: string; size?: number }) {
  const { lang } = useLang();
  const [src, setSrc] = useState('');

  useEffect(() => {
    let alive = true;
    if (!value) {
      setSrc('');
      return;
    }
    QRCode.toDataURL(value, {
      width: size,
      margin: 2,
      errorCorrectionLevel: 'M',
      color: { dark: '#0b1120', light: '#f8fafc' },
    })
      .then((url) => {
        if (alive) setSrc(url);
      })
      .catch(() => {
        if (alive) setSrc('');
      });
    return () => {
      alive = false;
    };
  }, [value, size]);

  if (!src) {
    return (
      <div
        style={{ width: size, height: size }}
        className="flex items-center justify-center rounded-md border border-[#334155] bg-[#f8fafc] font-mono text-[10px] text-[#475569]"
      >
        {lang === 'en' ? 'Preparing QR...' : 'QR hazırlanıyor...'}
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={value}
      width={size}
      height={size}
      draggable={false}
      style={{ width: size, height: size, imageRendering: 'pixelated' }}
      className="block rounded-md border border-[#334155] bg-[#f8fafc]"
    />
  );
}
