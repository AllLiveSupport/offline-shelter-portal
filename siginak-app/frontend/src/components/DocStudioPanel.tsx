import { useEffect, useState } from 'react';
import { FileCheck2, Plus, Printer, Save, Trash2 } from 'lucide-react';
import { QrCanvas } from './QrCanvas';

type TemplateType = 'damage' | 'contacts' | 'ration' | 'petition';

interface DocRecord {
  id: string;
  template: TemplateType;
  title: string;
  payload: Record<string, string>;
  verification_sha256: string;
  created_at: number;
}

export function DocStudioPanel({ isEn }: { isEn: boolean }) {
  const [tmpl, setTmpl] = useState<TemplateType>('damage');
  const [records, setRecords] = useState<DocRecord[]>([]);
  const [title, setTitle] = useState('');
  const [fields, setFields] = useState<Record<string, string>>({
    location: '',
    coords: '',
    officer: '',
    witness: '',
    severity: 'Orta Hasar',
    details: '',
    tableRows: '1) İçme Suyu — 12 L — Teslim Alındı\n2) Kuru Gıda Kolisi — 2 Adet — Teslim Alındı',
    institution: 'AFAD / İLÇE KRİZ MASASI BAŞKANLIĞINA',
  });
  const [saving, setSaving] = useState(false);
  const [msg, setMsg] = useState('');

  const load = async () => {
    try {
      const r = await fetch('/api/docs/records');
      if (r.ok) {
        const j = await r.json();
        setRecords(j.records || []);
      }
    } catch {}
  };

  useEffect(() => {
    load();
  }, []);

  const templateTitle = (t: TemplateType) => {
    if (isEn) {
      return t === 'damage' ? 'Damage Assessment Record'
        : t === 'contacts' ? 'Emergency Roster & Rally Contacts'
          : t === 'ration' ? 'Supply & Ration Distribution Sheet'
            : 'Official Aid Request / Petition';
    }
    return t === 'damage' ? 'HASAR TESPİT TUTANAĞI'
      : t === 'contacts' ? 'ACİL İLETİŞİM & TOPLANMA LİSTESİ'
        : t === 'ration' ? 'ERZAK & MALZEME DAĞITIM ÇİZELGESİ'
          : 'RESMİ DİLEKÇE & YARDIM TALEP FORMU';
  };

  const qrPayload = JSON.stringify({
    doc: tmpl,
    t: title.trim() || templateTitle(tmpl),
    loc: fields.location,
    c: fields.coords,
    by: fields.officer,
    ts: new Date().toISOString().slice(0, 16),
  });

  const saveDoc = async () => {
    setSaving(true);
    setMsg('');
    try {
      const r = await fetch('/api/docs/records', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          template: tmpl,
          title: title.trim() || templateTitle(tmpl),
          payload: fields,
        }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        setRecords(j.store?.records || []);
        setMsg(isEn ? 'Official record saved to disk!' : 'Resmi tutanak/belge diske kaydedildi ve QR doğrulaması eklendi!');
      }
    } finally {
      setSaving(false);
    }
  };

  const deleteDoc = async (id: string) => {
    const r = await fetch('/api/docs/records', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ delete_id: id }),
    });
    const j = await r.json();
    if (j?.ok) setRecords(j.store?.records || []);
  };

  const setField = (k: string, v: string) => setFields((prev) => ({ ...prev, [k]: v }));

  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-4 space-y-3 no-print">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-bold text-[#f8fafc] flex items-center gap-2">
              <FileCheck2 className="h-4 w-4 text-[#f59e0b]" />
              {isEn ? 'Offline Document & Official Record Studio' : 'Çevrimdışı Belge & Tutanak Stüdyosu'}
            </h3>
            <p className="text-xs text-[#94a3b8]">
              {isEn ? 'Fill official disaster forms offline -> save on USB -> print or export as QR-verified PDF.' : 'Hazır resmi şablonları çevrimdışı doldurun → diske kaydedin → QR doğrulamalı PDF veya doğrudan yazıcı çıktısı alın.'}
            </p>
          </div>
          <button
            type="button"
            onClick={() => window.print()}
            className="rounded-lg bg-[#10b981] px-3 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#34d399]"
          >
            <Printer className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Print / Export PDF' : 'PDF Kaydet / Yazdır'}
          </button>
        </div>

        <div className="flex flex-wrap gap-2 text-xs">
          {(['damage', 'contacts', 'ration', 'petition'] as TemplateType[]).map((tKey) => (
            <button
              key={tKey}
              type="button"
              onClick={() => setTmpl(tKey)}
              className={`rounded-lg border px-3 py-1.5 font-semibold ${tmpl === tKey ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
            >
              {templateTitle(tKey)}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 text-xs">
          <input value={title} onChange={(e) => setTitle(e.target.value)} placeholder={templateTitle(tmpl)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={fields.location || ''} onChange={(e) => setField('location', e.target.value)} placeholder={isEn ? 'District / Building / Shelter Name' : 'Mahalle / Bina / Sığınak Adı'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          <input value={fields.coords || ''} onChange={(e) => setField('coords', e.target.value)} placeholder={isEn ? 'GPS Coords (optional)' : 'GPS Koordinatı (opsiyonel)'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#7bd0ff]" />
          <input value={fields.officer || ''} onChange={(e) => setField('officer', e.target.value)} placeholder={isEn ? 'Prepared by / Responsible Name' : 'Düzenleyen Yetkili / Sorumlu'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          {tmpl === 'damage' && (
            <>
              <select value={fields.severity || 'Orta Hasar'} onChange={(e) => setField('severity', e.target.value)} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]">
                <option value="Hasarsız / Oturulabilir">Hasarsız / Oturulabilir</option>
                <option value="Az Hasarlı">Az Hasarlı</option>
                <option value="Orta Hasarlı">Orta Hasarlı (Tahliye)</option>
                <option value="Ağır Hasarlı / Girilmez">Ağır Hasarlı / Girilmez</option>
                <option value="Yıkık / Enkaz">Yıkık / Enkaz</option>
              </select>
              <input value={fields.witness || ''} onChange={(e) => setField('witness', e.target.value)} placeholder={isEn ? 'Witnesses' : 'Tanıklar / Komşu Temsilcisi'} className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
            </>
          )}
          {tmpl === 'petition' && (
            <input value={fields.institution || ''} onChange={(e) => setField('institution', e.target.value)} placeholder={isEn ? 'Recipient Authority' : 'Muhatap Makam'} className="md:col-span-2 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          )}
          <textarea value={fields.details || ''} onChange={(e) => setField('details', e.target.value)} rows={3} placeholder={isEn ? 'Main body / observations / request summary...' : 'Resmi açıklama / durum tespiti / talep metni...'} className="md:col-span-2 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#f8fafc]" />
          {(tmpl === 'contacts' || tmpl === 'ration') && (
            <textarea value={fields.tableRows || ''} onChange={(e) => setField('tableRows', e.target.value)} rows={4} placeholder={isEn ? 'One item/person per line...' : 'Her satıra 1 kişi / erzak kalemi yazın (Ad - Miktar - İmza)...'} className="md:col-span-2 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 font-mono text-[#f8fafc]" />
          )}
        </div>

        <div className="flex items-center gap-3">
          <button type="button" disabled={saving} onClick={saveDoc} className="rounded-lg bg-[#f59e0b] px-4 py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]">
            <Save className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Save Record to Archive' : 'Belgeyi Arşive Kaydet'}
          </button>
          {msg && <span className="text-xs text-[#56e5a9]">{msg}</span>}
        </div>
      </div>

      {/* Live A4 Printable Preview with Verification QR */}
      <div className="print-doc-page rounded-xl border border-[#334155] bg-white p-6 text-[#0f172a] shadow-lg space-y-4">
        <div className="flex items-start justify-between border-b-2 border-[#0f172a] pb-3 gap-4">
          <div>
            <div className="text-xs font-bold uppercase tracking-widest text-[#475569]">SIĞINAK PORTAL — ÇEVRİMDIŞI RESMİ BELGE</div>
            <h2 className="text-lg font-extrabold">{title.trim() || templateTitle(tmpl)}</h2>
            <div className="text-xs text-[#475569] mt-1">
              Tarih: {new Date().toLocaleString(isEn ? 'en-US' : 'tr-TR')} • Konum: {fields.location || '—'} {fields.coords ? `(${fields.coords})` : ''}
            </div>
          </div>
          <div className="shrink-0 text-center">
            <QrCanvas value={qrPayload} size={88} />
            <div className="text-[9px] font-mono text-[#475569] mt-0.5">DOĞRULAMA QR</div>
          </div>
        </div>

        {tmpl === 'petition' && (
          <div className="font-bold text-sm text-center py-1">{fields.institution}</div>
        )}
        {tmpl === 'damage' && (
          <div className="rounded border border-[#cbd5e1] bg-[#f8fafc] p-2 text-xs">
            <b>Tespit Derecesi:</b> {fields.severity || '—'} &nbsp;|&nbsp; <b>Tanık:</b> {fields.witness || '—'}
          </div>
        )}
        <div className="text-sm whitespace-pre-wrap leading-relaxed min-h-[70px]">
          {fields.details || (isEn ? 'Document details will render here cleanly on A4 PDF printout.' : 'Yukarıya girilen açıklama ve tutanak metni burada resmi A4 baskı düzeninde görünür.')}
        </div>
        {(tmpl === 'contacts' || tmpl === 'ration') && (
          <table className="w-full border-collapse text-xs">
            <thead>
              <tr className="bg-[#f1f5f9]">
                <th className="border border-[#94a3b8] p-1.5 text-left">#</th>
                <th className="border border-[#94a3b8] p-1.5 text-left">{tmpl === 'ration' ? 'Malzeme / Aile / Miktar' : 'Ad Soyad / İletişim / Kan Grubu'}</th>
                <th className="border border-[#94a3b8] p-1.5 text-left w-32">İmza / Onay</th>
              </tr>
            </thead>
            <tbody>
              {(fields.tableRows || '').split('\n').filter(Boolean).map((row, idx) => (
                <tr key={idx}>
                  <td className="border border-[#cbd5e1] p-1.5 font-mono">{idx + 1}</td>
                  <td className="border border-[#cbd5e1] p-1.5">{row}</td>
                  <td className="border border-[#cbd5e1] p-1.5"></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}

        <div className="grid grid-cols-2 gap-8 pt-6 text-xs">
          <div className="border-t border-[#475569] pt-1"><b>Düzenleyen:</b> {fields.officer || '__________________'}</div>
          <div className="border-t border-[#475569] pt-1"><b>Teslim Alan / Şahit İmza:</b> {fields.witness || '__________________'}</div>
        </div>
      </div>

      {/* Saved Archive */}
      {records.length > 0 && (
        <div className="tactical-panel rounded-xl p-4 space-y-2 no-print">
          <div className="text-xs font-bold text-[#f8fafc]">{isEn ? `Saved Official Records (${records.length})` : `Kayıtlı Tutanaklar (${records.length})`}</div>
          <div className="space-y-1.5">
            {records.map((rec) => (
              <div key={rec.id} className="flex items-center justify-between rounded border border-[#1e293b] bg-[#0b1120] px-3 py-2 text-xs">
                <div>
                  <span className="font-bold text-[#ffc174]">{rec.title}</span>
                  <span className="ml-2 font-mono text-[10px] text-[#7bd0ff]">SHA:{rec.verification_sha256}</span>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => { setTmpl(rec.template); setTitle(rec.title); setFields(rec.payload); }}
                    className="rounded border border-[#334155] px-2 py-0.5 text-[11px] text-[#cbd5e1]"
                  >
                    <Plus className="inline h-3 w-3 mr-0.5" />{isEn ? 'Load' : 'Aç'}
                  </button>
                  <button type="button" onClick={() => deleteDoc(rec.id)} className="text-[#fca5a5]"><Trash2 className="h-3.5 w-3.5" /></button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

