import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeft, BookOpen, Compass, Download, ExternalLink, FileCode2, FileText,
  Film, Folder, FolderPlus, Globe, HardDrive, Image as ImageIcon, Maximize2,
  Minimize2, Music, Pencil, RefreshCw, Search, Trash2, Upload, X
} from 'lucide-react';
import { useLang } from '../i18n';
import type { PageId, SystemSnapshot } from '../types';

interface FsEntry {
  name: string;
  rel_path: string;
  is_dir: boolean;
  size: number;
  modified: number;
  kind: string;
}

interface SitePackage {
  name: string;
  title: string;
  rel_path: string;
  url: string;
  folder_rel: string;
  page_count: number;
  size: number;
  category: string;
}

interface SiteInventory {
  usb_root: string;
  sites: FsEntry[];
  site_packages?: SitePackage[];
  videos: FsEntry[];
  audios: FsEntry[];
  images: FsEntry[];
  pdfs: FsEntry[];
  epubs?: FsEntry[];
  maps: FsEntry[];
  zims: FsEntry[];
}

interface EduTrackItem {
  id: string;
  title: string;
  rel_path: string;
  kind: string;
  category: string;
  mime: string;
  href: string;
  alternate_href?: string | null;
  size_bytes: number;
  summary: string;
}

interface EduFeedRes {
  ok: boolean;
  opds_url: string;
  opds_lan_url: string;
  totals: Record<string, number>;
  tracks: {
    id: string;
    title_tr: string;
    title_en: string;
    opds_href: string;
    items: EduTrackItem[];
  }[];
}

type ViewerItem = {
  kind: 'html' | 'video' | 'audio' | 'image' | 'doc';
  title: string;
  rel_path: string;
  url: string;
  textPreview?: string;
};

function fmtSize(bytes: number) {
  if (!bytes) return '0 B';
  if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(2)} GB`;
  if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${bytes} B`;
}

function encodeRel(rel: string) {
  return rel.split('/').map((seg) => encodeURIComponent(seg)).join('/');
}

export function DiskMediaExplorer({
  snap,
  visible = true,
  onOpenPdf,
  onNavigate,
}: {
  snap: SystemSnapshot;
  visible?: boolean;
  onOpenPdf: (file: string, page: number) => void;
  onNavigate: (p: PageId) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [sub, setSub] = useState<'sitemap' | 'education' | 'explorer'>('sitemap');
  const [inv, setInv] = useState<SiteInventory | null>(null);
  const [eduFeed, setEduFeed] = useState<EduFeedRes | null>(null);
  const [curDir, setCurDir] = useState('09_OZEL_ARSIV');
  const [entries, setEntries] = useState<FsEntry[]>([]);
  const [filterQ, setFilterQ] = useState('');
  const [siteTab, setSiteTab] = useState<'sites' | 'videos' | 'pdfs' | 'epubs' | 'audios' | 'images' | 'maps' | 'zims'>('sites');
  const [newDirName, setNewDirName] = useState('');
  const [statusMsg, setStatusMsg] = useState('');
  const [uploadPct, setUploadPct] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [viewer, setViewer] = useState<ViewerItem | null>(null);
  const [viewerFs, setViewerFs] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const audioRef = useRef<HTMLAudioElement>(null);

  useEffect(() => {
    if (!visible) {
      try { videoRef.current?.pause(); } catch {}
      try { audioRef.current?.pause(); } catch {}
    }
  }, [visible]);

  const loadSites = async () => {
    try {
      const [r, er] = await Promise.all([
        fetch('/api/fs/sites'),
        fetch('/api/education/courses').catch(() => null),
      ]);
      if (r.ok) setInv(await r.json());
      if (er && er.ok) setEduFeed(await er.json());
    } catch {}
  };

  const loadDir = async (dirPath = curDir) => {
    setBusy(true);
    try {
      const r = await fetch(`/api/fs/list?dir=${encodeURIComponent(dirPath)}`);
      const j = await r.json();
      if (j.ok) {
        setCurDir(j.dir || '');
        setEntries(j.entries || []);
      }
    } catch {}
    setBusy(false);
  };

  useEffect(() => {
    loadSites();
    loadDir('09_OZEL_ARSIV');
  }, [snap.usb_root]);

  useEffect(() => {
    const onRef = () => {
      loadSites();
      loadDir(curDir || '09_OZEL_ARSIV');
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, [curDir]);

  const openEntry = async (item: FsEntry) => {
    if (item.is_dir) {
      setSub('explorer');
      loadDir(item.rel_path);
      return;
    }
    const enc = encodeRel(item.rel_path);
    if (item.kind === 'html') {
      setViewer({
        kind: 'html',
        title: item.name,
        rel_path: item.rel_path,
        url: `/local-site/${enc}`,
      });
    } else if (item.kind === 'video') {
      setViewer({
        kind: 'video',
        title: item.name,
        rel_path: item.rel_path,
        url: `/local-media/${enc}`,
      });
    } else if (item.kind === 'audio') {
      setViewer({
        kind: 'audio',
        title: item.name,
        rel_path: item.rel_path,
        url: `/local-media/${enc}`,
      });
    } else if (item.kind === 'image') {
      setViewer({
        kind: 'image',
        title: item.name,
        rel_path: item.rel_path,
        url: `/local-media/${enc}`,
      });
    } else if (item.kind === 'pdf') {
      onOpenPdf(item.rel_path, 1);
    } else if (item.kind === 'epub') {
      window.open(`/local-media/${enc}`, '_blank');
    } else if (item.kind === 'doc') {
      try {
        const txt = await fetch(`/local-media/${enc}`).then((r) => r.text());
        setViewer({
          kind: 'doc',
          title: item.name,
          rel_path: item.rel_path,
          url: `/local-media/${enc}`,
          textPreview: txt.slice(0, 60000),
        });
      } catch {
        setStatusMsg(isEn ? 'Could not read document preview.' : 'Metin önizlemesi okunamadı.');
      }
    } else if (item.kind === 'zim') {
      onNavigate('search_kiwix');
    } else if (item.kind === 'map') {
      onNavigate('map');
    } else {
      window.open(`/local-media/${enc}`, '_blank');
    }
  };

  const handleMkdir = async () => {
    const clean = newDirName.trim().replace(/[/\\]+/g, '_');
    if (!clean) return;
    const rel = curDir ? `${curDir}/${clean}` : clean;
    try {
      const r = await fetch('/api/fs/mkdir', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rel_path: rel }),
      });
      const j = await r.json();
      if (j.ok) {
        setNewDirName('');
        setStatusMsg(isEn ? `Folder created: ${rel}` : `Klasör oluşturuldu: ${rel}`);
        loadDir(curDir);
        loadSites();
      } else {
        setStatusMsg(j.error || 'Hata');
      }
    } catch (e: any) {
      setStatusMsg(String(e?.message || e));
    }
  };

  const uploadSingleWithProgress = (targetDir: string, file: File): Promise<{ ok: boolean; error?: string }> =>
    new Promise((resolve) => {
      const xhr = new XMLHttpRequest();
      xhr.open('POST', `/api/fs/upload?dir=${encodeURIComponent(targetDir)}&filename=${encodeURIComponent(file.name)}`);
      xhr.upload.onprogress = (ev) => {
        if (ev.lengthComputable && ev.total > 0) {
          setUploadPct(Math.round((ev.loaded / ev.total) * 100));
        }
      };
      xhr.onload = () => {
        try {
          const j = JSON.parse(xhr.responseText || '{}');
          resolve(j.ok ? { ok: true } : { ok: false, error: j.error || `HTTP ${xhr.status}` });
        } catch {
          resolve({ ok: xhr.status >= 200 && xhr.status < 300, error: `HTTP ${xhr.status}` });
        }
      };
      xhr.onerror = () => resolve({ ok: false, error: isEn ? 'Network upload error' : 'Yükleme ağ hatası' });
      xhr.send(file);
    });

  const handleUploadFiles = async (files: FileList | null) => {
    if (!files || !files.length) return;
    const targetDir = curDir || '09_OZEL_ARSIV';
    const maxBytes = 512 * 1024 * 1024;
    setBusy(true);
    let okCount = 0;
    for (const f of Array.from(files)) {
      if (f.size > maxBytes) {
        setStatusMsg(isEn ? `${f.name} exceeds 512 MiB upload limit.` : `${f.name} 512 MiB yükleme sınırını aşıyor.`);
        continue;
      }
      setUploadPct(0);
      setStatusMsg(isEn ? `Uploading ${f.name}...` : `${f.name} diske yazılıyor...`);
      const res = await uploadSingleWithProgress(targetDir, f);
      if (res.ok) okCount++;
      else setStatusMsg(res.error || (isEn ? `Error: ${f.name}` : `Hata: ${f.name}`));
    }
    setUploadPct(null);
    setBusy(false);
    if (okCount > 0) {
      setStatusMsg(isEn ? `${okCount} file(s) saved to ${targetDir}` : `${okCount} dosya "${targetDir}" klasörüne kaydedildi.`);
      loadDir(targetDir);
      loadSites();
    }
  };

  const handleRename = async (item: FsEntry) => {
    const next = window.prompt(isEn ? `Rename "${item.name}" to:` : `"${item.name}" için yeni ad:`, item.name);
    if (!next || !next.trim() || next.trim() === item.name) return;
    try {
      const r = await fetch('/api/fs/rename', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rel_path: item.rel_path, new_name: next.trim() }),
      });
      const j = await r.json();
      if (j.ok) {
        setStatusMsg(isEn ? `Renamed to ${next.trim()}` : `Yeniden adlandırıldı: ${next.trim()}`);
        loadDir(curDir);
        loadSites();
      } else {
        setStatusMsg(j.error || (isEn ? 'Rename failed' : 'Ad değiştirilemedi'));
      }
    } catch (e: any) {
      setStatusMsg(String(e?.message || e));
    }
  };

  const handleDelete = async (item: FsEntry) => {
    const ok = window.confirm(
      isEn
        ? `Delete "${item.rel_path}" permanently from disk?`
        : `"${item.rel_path}" kalıcı olarak diskten silinsin mi?`
    );
    if (!ok) return;
    try {
      const r = await fetch('/api/fs/delete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rel_path: item.rel_path }),
      });
      const j = await r.json();
      if (j.ok) {
        setStatusMsg(isEn ? `Deleted: ${item.name}` : `Silindi: ${item.name}`);
        loadDir(curDir);
        loadSites();
      } else {
        setStatusMsg(j.error || 'Silinemedi');
      }
    } catch (e: any) {
      setStatusMsg(String(e?.message || e));
    }
  };

  const filteredEntries = useMemo(() => {
    const q = filterQ.trim().toLowerCase();
    if (!q) return entries;
    return entries.filter((e) => e.name.toLowerCase().includes(q) || e.rel_path.toLowerCase().includes(q));
  }, [entries, filterQ]);

  const activeSiteItems = useMemo(() => {
    if (!inv) return [];
    const list = inv[siteTab] || [];
    const q = filterQ.trim().toLowerCase();
    return q ? list.filter((i) => i.name.toLowerCase().includes(q) || i.rel_path.toLowerCase().includes(q)) : list;
  }, [inv, siteTab, filterQ]);

  const breadcrumbs = curDir ? curDir.split('/').filter(Boolean) : [];

  const quickShortcuts = [
    ['09_OZEL_ARSIV', isEn ? '09 Custom Archive' : '09 Özel Arşiv'],
    ['09_OZEL_ARSIV/Videolar', isEn ? 'Videos' : 'Videolar'],
    ['09_OZEL_ARSIV/Siteler', isEn ? 'HTML Sites' : 'HTML Siteler'],
    ['09_OZEL_ARSIV/Dokumanlar', isEn ? 'Documents' : 'Dokümanlar'],
    ['', isEn ? 'Disk Root /' : 'Disk Kökü /'],
    ['00_REHBER_VE_BELGELER', isEn ? '00 Guides' : '00 Rehberler'],
    ['01_KIWIX_ZIM_ARSIVI', '01 Kiwix ZIM'],
    ['02_HARITALAR_VE_POI', isEn ? '02 Maps & POI' : '02 Harita & POI'],
    ['03_PDF_KITAP_KUTUPHANESI', isEn ? '03 PDF Library' : '03 PDF Kütüphane'],
    ['07_KISISEL_YEDEK_SIFRELI', isEn ? '07 Encrypted Vault' : '07 Kişisel Kasa'],
    ['SIGINAK_DURUM', isEn ? 'Saved Disk State' : 'SIGINAK_DURUM'],
  ];

  const iconFor = (kind: string) => {
    if (kind === 'dir') return <Folder className="h-4 w-4 text-[#f59e0b]" />;
    if (kind === 'html') return <Globe className="h-4 w-4 text-[#38bdf8]" />;
    if (kind === 'video') return <Film className="h-4 w-4 text-[#f472b6]" />;
    if (kind === 'audio') return <Music className="h-4 w-4 text-[#a78bfa]" />;
    if (kind === 'image') return <ImageIcon className="h-4 w-4 text-[#34d399]" />;
    if (kind === 'pdf') return <FileText className="h-4 w-4 text-[#fb7185]" />;
    if (kind === 'epub') return <BookOpen className="h-4 w-4 text-[#c084fc]" />;
    if (kind === 'zim') return <BookOpen className="h-4 w-4 text-[#10b981]" />;
    if (kind === 'map') return <Compass className="h-4 w-4 text-[#fbbf24]" />;
    return <FileCode2 className="h-4 w-4 text-[#94a3b8]" />;
  };

  return (
    <div className="space-y-4">
      {/* Header */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="rounded-lg bg-[#38bdf8]/15 p-2.5 text-[#38bdf8] border border-[#38bdf8]/30">
            <HardDrive className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-[#f8fafc]">
              {isEn ? 'Custom Archive, Offline Sites, Media & Disk File Explorer' : 'Özel Arşiv, Çevrimdışı Site Haritası, Video & Disk Klasör Gezgini'}
            </h2>
            <p className="text-xs text-[#94a3b8]">
              {isEn
                ? `Free space ready on disk: ${snap.disk_free_gb.toFixed(1)} GB • Drop videos, HTML sites, PDFs, or ZIMs inside 09_OZEL_ARSIV or any folder.`
                : `Diskteki hazır boş alan: ${snap.disk_free_gb.toFixed(1)} GB • 09_OZEL_ARSIV veya herhangi bir klasöre video, HTML site, PDF, ZIM ve harita ekleyip doğrudan buradan açabilirsiniz.`}
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2 text-xs font-semibold">
          <button
            onClick={() => setSub('sitemap')}
            className={`rounded border px-3 py-1.5 ${sub === 'sitemap' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Globe className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Site Map & Media Discovery' : 'Site Haritası & Medya Keşfi'}
          </button>
          <button
            onClick={() => setSub('education')}
            className={`rounded border px-3 py-1.5 ${sub === 'education' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <BookOpen className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Education & OPDS (${eduFeed?.totals?.all ?? 0})` : `Eğitim & OPDS (${eduFeed?.totals?.all ?? 0})`}
          </button>
          <button
            onClick={() => setSub('explorer')}
            className={`rounded border px-3 py-1.5 ${sub === 'explorer' ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Folder className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Folder Browser & Upload' : 'Klasör Gezgini & Dosya Ekle'}
          </button>
          <button
            onClick={() => { loadSites(); loadDir(curDir); }}
            className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1] hover:border-[#f59e0b]"
            title={isEn ? 'Refresh disk scan' : 'Diski yeniden tara'}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? 'animate-spin' : ''}`} />
          </button>
        </div>
      </div>

      {/* Inline Status Banner */}
      {statusMsg && (
        <div className="flex items-center justify-between rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-3 py-2 text-xs text-[#7bd0ff]">
          <span>{statusMsg}</span>
          <button onClick={() => setStatusMsg('')} className="font-bold hover:text-white">×</button>
        </div>
      )}

      {/* Search + Upload Bar */}
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[#334155] bg-[#111827] p-3 text-xs">
        <div className="relative flex-1 min-w-[220px]">
          <Search className="absolute left-3 top-2.5 h-3.5 w-3.5 text-[#94a3b8]" />
          <input
            value={filterQ}
            onChange={(e) => setFilterQ(e.target.value)}
            placeholder={isEn ? 'Filter sites, videos, PDFs, folders...' : 'Site, video, PDF, ZIM veya klasör ara...'}
            className="w-full rounded border border-[#334155] bg-[#0b1120] py-2 pl-8 pr-3 text-[#f8fafc]"
          />
        </div>
        <input
          ref={fileInputRef}
          type="file"
          multiple
          className="hidden"
          onChange={(e) => { handleUploadFiles(e.target.files); e.target.value = ''; }}
        />
        <button
          onClick={() => fileInputRef.current?.click()}
          disabled={busy}
          className="rounded bg-[#10b981] px-3.5 py-2 font-bold text-[#0b1120] hover:bg-[#34d399] disabled:opacity-50"
        >
          <Upload className="inline h-3.5 w-3.5 mr-1" />
          {uploadPct !== null
            ? `${uploadPct}%`
            : (isEn ? `Upload to ${curDir || 'Disk'}` : `"${curDir || 'Disk'}" Klasörüne Dosya Ekle`)}
        </button>
      </div>

      {/* Active Embedded Media / Site / Doc Viewer */}
      {viewer && (
        <div className={viewerFs ? 'fixed inset-0 z-50 bg-[#050811] flex flex-col p-3 gap-2' : 'rounded-lg border border-[#f59e0b]/60 bg-[#080e1d] overflow-hidden flex flex-col'}>
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#334155] bg-[#111827] px-3 py-2 text-xs">
            <div className="flex items-center gap-2 min-w-0">
              {iconFor(viewer.kind)}
              <span className="font-bold text-[#f8fafc] truncate">{viewer.title}</span>
              <span className="hidden sm:inline font-mono text-[10px] text-[#94a3b8] truncate">({viewer.rel_path})</span>
            </div>
            <div className="flex items-center gap-1.5">
              <a
                href={viewer.url}
                download={viewer.title}
                className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[#cbd5e1] hover:border-[#38bdf8]"
              >
                <Download className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Download' : 'İndir'}
              </a>
              <a
                href={viewer.url}
                target="_blank"
                rel="noreferrer"
                className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[#cbd5e1] hover:border-[#38bdf8]"
              >
                <ExternalLink className="inline h-3.5 w-3.5" />
              </a>
              <button
                onClick={() => setViewerFs((v) => !v)}
                className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 font-bold text-[#7bd0ff]"
              >
                {viewerFs ? <Minimize2 className="inline h-3.5 w-3.5 mr-1" /> : <Maximize2 className="inline h-3.5 w-3.5 mr-1" />}
                {viewerFs ? (isEn ? 'Minimize' : 'Küçült') : (isEn ? 'Fullscreen' : 'Tam Ekran')}
              </button>
              <button
                onClick={() => { setViewer(null); setViewerFs(false); }}
                className="rounded border border-[#ffdad6]/30 bg-[#93000a]/40 px-2.5 py-1 font-bold text-[#ffb4ab]"
              >
                <X className="inline h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <div className={viewerFs ? 'flex-1 min-h-0 flex items-center justify-center bg-black' : 'bg-[#050811]'}>
            {viewer.kind === 'html' && (
              <iframe
                src={viewer.url}
                sandbox="allow-scripts allow-forms"
                title={viewer.title}
                className={viewerFs ? 'h-full w-full bg-white' : 'h-[580px] w-full bg-white'}
              />
            )}
            {viewer.kind === 'video' && (
              <video
                ref={videoRef}
                src={viewer.url}
                controls
                autoPlay
                className={viewerFs ? 'max-h-full w-full' : 'max-h-[540px] w-full bg-black'}
              />
            )}
            {viewer.kind === 'audio' && (
              <div className="p-8 flex flex-col items-center gap-4">
                <Music className="h-12 w-12 text-[#a78bfa]" />
                <div className="text-sm font-bold text-[#f8fafc]">{viewer.title}</div>
                <audio ref={audioRef} src={viewer.url} controls autoPlay className="w-full max-w-xl" />
              </div>
            )}
            {viewer.kind === 'image' && (
              <div className="p-4 flex justify-center">
                <img src={viewer.url} alt={viewer.title} className={viewerFs ? 'max-h-[85vh] object-contain' : 'max-h-[520px] object-contain rounded'} />
              </div>
            )}
            {viewer.kind === 'doc' && (
              <pre className="max-h-[520px] overflow-auto p-4 font-mono text-xs leading-relaxed text-[#e2e8f0] whitespace-pre-wrap">
                {viewer.textPreview}
              </pre>
            )}
          </div>
        </div>
      )}

      {sub === 'sitemap' ? (
        <div className="space-y-4">
          {/* Site Map Overview Pills */}
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4 xl:grid-cols-8 text-xs">
            {[
              ['sites', isEn ? 'HTML Sites' : 'HTML Siteler', inv?.site_packages?.length ?? inv?.sites.length ?? 0, Globe, '#38bdf8'],
              ['videos', isEn ? 'Videos' : 'Videolar', inv?.videos.length ?? 0, Film, '#f472b6'],
              ['pdfs', isEn ? 'PDF Manuals' : 'PDF Kitaplar', inv?.pdfs.length ?? 0, FileText, '#fb7185'],
              ['epubs', isEn ? 'EPUB / OPDS' : 'EPUB E-Kitap', inv?.epubs?.length ?? 0, BookOpen, '#c084fc'],
              ['audios', isEn ? 'Audio / Radio' : 'Ses / Kayıt', inv?.audios.length ?? 0, Music, '#a78bfa'],
              ['images', isEn ? 'Images / Charts' : 'Görseller', inv?.images.length ?? 0, ImageIcon, '#34d399'],
              ['maps', isEn ? 'Custom Maps' : 'Haritalar (.pm/.gpx)', inv?.maps.length ?? 0, Compass, '#fbbf24'],
              ['zims', 'Kiwix ZIM', inv?.zims.length ?? 0, BookOpen, '#10b981'],
            ].map(([id, label, count, Icon, color]: any) => (
              <button
                key={id}
                onClick={() => setSiteTab(id)}
                className={`rounded-lg border p-3 text-left transition ${
                  siteTab === id ? 'border-[#f59e0b] bg-[#1e293b]' : 'border-[#334155] bg-[#111827] hover:border-[#475569]'
                }`}
              >
                <div className="flex items-center justify-between">
                  <Icon className="h-4 w-4" style={{ color }} />
                  <span className="font-mono text-sm font-bold text-[#f8fafc]">{count}</span>
                </div>
                <div className="mt-1.5 font-semibold text-[#cbd5e1] truncate">{label}</div>
              </button>
            ))}
          </div>

          {/* Open-Source Custom Expansion Guide */}
          <div className="rounded-lg border border-[#1e293b] bg-[#0b1120] p-3.5 text-xs text-[#cbd5e1] flex flex-wrap items-center justify-between gap-3">
            <div>
              <span className="font-bold text-[#f59e0b]">
                {isEn ? 'How to expand this disk with open-source content:' : 'Boş alanı açık kaynaklı içerikle nasıl genişletebilirsiniz:'}
              </span>{' '}
              {isEn
                ? 'Drop offline HTML websites (SingleFile/HTTrack) into 09_OZEL_ARSIV/Siteler/, MP4 training videos into 09_OZEL_ARSIV/Videolar/, ZIM packages into 01_KIWIX_ZIM_ARSIVI/, or Protomaps/OSM PMTiles into 02_HARITALAR_VE_POI/Web_Harita/data/.'
                : 'HTTrack/SingleFile ile indirilen çevrimdışı HTML siteleri 09_OZEL_ARSIV/Siteler/ altına, eğitim videolarını 09_OZEL_ARSIV/Videolar/ altına, Kiwix .zim arşivlerini 01_KIWIX_ZIM_ARSIVI/ altına, OpenStreetMap/Protomaps özel .pmtiles haritalarınızı 02_HARITALAR_VE_POI/Web_Harita/data/ içine atmanız yeterlidir.'}
            </div>
            <button
              onClick={() => { setSub('explorer'); loadDir('09_OZEL_ARSIV'); }}
              className="shrink-0 rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1.5 font-semibold text-[#7bd0ff]"
            >
              {isEn ? 'Open 09_OZEL_ARSIV' : '09_OZEL_ARSIV Klasörünü Aç'}
            </button>
          </div>

          {/* Discovered Site Map Cards */}
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {['sites', 'videos', 'pdfs', 'epubs', 'audios', 'images', 'maps', 'zims'].includes(siteTab) && siteTab === 'sites' && (inv?.site_packages?.length || 0) > 0 && (() => {
              const fq = filterQ.trim().toLowerCase();
              const pkgs = (inv?.site_packages || []).filter((p) => !fq || p.title.toLowerCase().includes(fq) || p.name.toLowerCase().includes(fq) || p.category.includes(fq));
              return pkgs.map((pkg) => (
                <div key={`pkg_${pkg.rel_path}`} className="rounded-lg border border-[#38bdf8]/40 bg-[#111827] p-3.5 flex flex-col justify-between gap-2.5 text-xs">
                  <div className="flex items-start gap-2.5 min-w-0">
                    <Globe className="h-4 w-4 text-[#38bdf8] mt-0.5 shrink-0" />
                    <div className="min-w-0 flex-1">
                      <div className="font-bold text-[#f8fafc] truncate">{pkg.title || pkg.name}</div>
                      <div className="font-mono text-[10px] text-[#94a3b8] truncate">{pkg.rel_path}</div>
                      <div className="mt-1 flex flex-wrap gap-1 font-mono text-[10px]">
                        <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-1.5 py-0.5 text-[#7bd0ff]">
                          {pkg.page_count} {isEn ? 'pages' : 'sayfa'}
                        </span>
                        <span className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-1.5 py-0.5 text-[#6ee7b7]">
                          {pkg.category}
                        </span>
                      </div>
                    </div>
                    <span className="shrink-0 font-mono text-[10px] text-[#7bd0ff]">{fmtSize(pkg.size)}</span>
                  </div>
                  <div className="flex items-center gap-2 pt-1">
                    <button
                      onClick={() => setViewer({ kind: 'html', title: pkg.title || pkg.name, rel_path: pkg.rel_path, url: pkg.url })}
                      className="flex-1 rounded bg-[#f59e0b] py-1.5 font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                    >
                      {isEn ? 'Open in Sandbox' : "Sandbox'ta Aç"}
                    </button>
                    <button
                      onClick={() => { setSub('explorer'); loadDir(pkg.folder_rel); }}
                      className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]"
                      title={isEn ? 'Show folder' : 'Klasörüne git'}
                    >
                      <Folder className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              ));
            })()}
            {(siteTab !== 'sites' || !(inv?.site_packages && inv.site_packages.length > 0)) && activeSiteItems.map((it) => (
              <div key={it.rel_path} className="rounded-lg border border-[#334155] bg-[#111827] p-3.5 flex flex-col justify-between gap-2.5 text-xs">
                <div className="flex items-start gap-2.5 min-w-0">
                  <div className="mt-0.5 shrink-0">{iconFor(it.kind)}</div>
                  <div className="min-w-0 flex-1">
                    <div className="font-bold text-[#f8fafc] truncate">{it.name}</div>
                    <div className="font-mono text-[10px] text-[#94a3b8] truncate">{it.rel_path}</div>
                  </div>
                  <span className="shrink-0 font-mono text-[10px] text-[#7bd0ff]">{fmtSize(it.size)}</span>
                </div>
                <div className="flex items-center gap-2 pt-1">
                  <button
                    onClick={() => openEntry(it)}
                    className="flex-1 rounded bg-[#f59e0b] py-1.5 font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                  >
                    {it.kind === 'video' ? (isEn ? 'Play Video' : 'Videoyu Oynat') :
                     it.kind === 'html' ? (isEn ? 'Open Site Inside App' : 'Siteyi Uygulamada Aç') :
                     it.kind === 'pdf' ? (isEn ? 'Open in PDF Reader' : 'PDF Okuyucuda Aç') :
                     it.kind === 'epub' ? (isEn ? 'Download EPUB' : 'EPUB İndir / Aç') :
                     it.kind === 'zim' ? (isEn ? 'Open in Kiwix' : 'Kiwix’te Aç') :
                     it.kind === 'map' ? (isEn ? 'Open Map Portal' : 'Haritada Aç') :
                     (isEn ? 'Open' : 'Aç & Görüntüle')}
                  </button>
                  <button
                    onClick={() => {
                      const parent = it.rel_path.includes('/') ? it.rel_path.slice(0, it.rel_path.lastIndexOf('/')) : '';
                      setSub('explorer');
                      loadDir(parent);
                    }}
                    className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1] hover:border-[#38bdf8]"
                    title={isEn ? 'Show containing folder' : 'Klasörüne git'}
                  >
                    <Folder className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
            {activeSiteItems.length === 0 && (
              <div className="col-span-full rounded-lg border border-dashed border-[#334155] bg-[#0b1120] p-6 text-center text-xs text-[#94a3b8]">
                {isEn
                  ? 'No files found in this category yet. Use the upload button above or place files into 09_OZEL_ARSIV.'
                  : 'Bu kategoride henüz dosya bulunamadı. Yukarıdan dosya yükleyebilir veya diskinizdeki 09_OZEL_ARSIV klasörüne kendi arşivlerinizi ekleyebilirsiniz.'}
              </div>
            )}
          </div>
        </div>
      ) : sub === 'education' ? (
        <div className="space-y-4">
          <div className="rounded-lg border border-[#10b981]/40 bg-[#0b1120] p-4 flex flex-wrap items-center justify-between gap-3 text-xs">
            <div className="space-y-1">
              <div className="font-bold text-[#6ee7b7] text-sm">
                {isEn ? 'Kolibri / Calibre-Web Style Offline Education & OPDS 1.2 Feed' : 'Kolibri / Calibre-Web Tarzı Çevrimdışı Eğitim ve OPDS 1.2 Akışı'}
              </div>
              <div className="text-[#cbd5e1]">
                {isEn
                  ? 'Point KOReader, Moon+ Reader, Librera, or Calibre to the OPDS URL below to browse all EPUB/PDF manuals over local Wi-Fi.'
                  : 'KOReader, Moon+ Reader, Librera veya Calibre içine aşağıdaki OPDS adresini girerek yerel Wi-Fi üzerinden tüm EPUB/PDF kitaplara ulaşabilirsiniz.'}
              </div>
              <div className="flex flex-wrap items-center gap-2 pt-1 font-mono text-[11px]">
                <span className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-[#7bd0ff]">
                  {eduFeed?.opds_lan_url || '/opds'}
                </span>
                <button
                  onClick={() => {
                    navigator.clipboard?.writeText(eduFeed?.opds_lan_url || `${window.location.origin}/opds`);
                    setStatusMsg(isEn ? 'OPDS URL copied to clipboard.' : 'OPDS adresi panoya kopyalandı.');
                  }}
                  className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 font-sans font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                >
                  {isEn ? 'Copy OPDS URL' : 'OPDS Adresini Kopyala'}
                </button>
                <a
                  href="/opds"
                  target="_blank"
                  rel="noreferrer"
                  className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1 font-sans font-semibold text-[#6ee7b7] hover:bg-[#10b981]/25"
                >
                  {isEn ? 'Inspect Atom XML (/opds)' : 'Atom XML Aç (/opds)'}
                </a>
                <a
                  href="/opds/education"
                  target="_blank"
                  rel="noreferrer"
                  className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2.5 py-1 font-sans font-semibold text-[#ffc174]"
                >
                  /opds/education
                </a>
              </div>
            </div>
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 font-mono text-center">
              <div className="rounded border border-[#334155] bg-[#111827] px-3 py-2">
                <div className="text-[10px] text-[#94a3b8]">{isEn ? 'EDUCATION' : 'EĞİTİM'}</div>
                <div className="text-sm font-bold text-[#6ee7b7]">{eduFeed?.totals?.education ?? 0}</div>
              </div>
              <div className="rounded border border-[#334155] bg-[#111827] px-3 py-2">
                <div className="text-[10px] text-[#94a3b8]">EPUB</div>
                <div className="text-sm font-bold text-[#c084fc]">{eduFeed?.totals?.epub ?? 0}</div>
              </div>
              <div className="rounded border border-[#334155] bg-[#111827] px-3 py-2">
                <div className="text-[10px] text-[#94a3b8]">PDF</div>
                <div className="text-sm font-bold text-[#fb7185]">{eduFeed?.totals?.pdf ?? 0}</div>
              </div>
              <div className="rounded border border-[#334155] bg-[#111827] px-3 py-2">
                <div className="text-[10px] text-[#94a3b8]">{isEn ? 'TOTAL' : 'TOPLAM'}</div>
                <div className="text-sm font-bold text-[#7bd0ff]">{eduFeed?.totals?.all ?? 0}</div>
              </div>
            </div>
          </div>

          {(eduFeed?.tracks || []).map((tr) => {
            const fq = filterQ.trim().toLowerCase();
            const list = fq
              ? tr.items.filter((x) => x.title.toLowerCase().includes(fq) || x.rel_path.toLowerCase().includes(fq))
              : tr.items;
            return (
              <div key={tr.id} className="rounded-lg border border-[#334155] bg-[#111827] p-3.5 space-y-2.5">
                <div className="flex items-center justify-between gap-2 border-b border-[#1e293b] pb-2 text-xs">
                  <span className="font-bold text-[#f8fafc]">{isEn ? tr.title_en : tr.title_tr} ({list.length})</span>
                  <a href={tr.opds_href} target="_blank" rel="noreferrer" className="font-mono text-[11px] text-[#7bd0ff] hover:underline">
                    {tr.opds_href} ↗
                  </a>
                </div>
                {list.length === 0 ? (
                  <p className="text-xs text-[#94a3b8]">
                    {isEn ? 'No items in this track yet — drop .epub / .pdf / TED & PhET ZIMs on disk.' : 'Bu kategoride henüz içerik yok — diske .epub / .pdf / TED & PhET ZIM ekleyebilirsiniz.'}
                  </p>
                ) : (
                  <div className="grid grid-cols-1 gap-2 md:grid-cols-2 xl:grid-cols-3">
                    {list.map((it) => (
                      <div key={it.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 flex flex-col justify-between gap-2 text-xs">
                        <div>
                          <div className="flex items-center justify-between gap-1">
                            <span className="font-semibold text-[#f8fafc] truncate">{it.title}</span>
                            <span className="rounded border border-[#334155] px-1.5 py-0.5 font-mono text-[10px] text-[#7bd0ff] uppercase">
                              {it.kind}
                            </span>
                          </div>
                          <div className="mt-1 font-mono text-[10px] text-[#94a3b8] truncate">{it.rel_path}</div>
                        </div>
                        <div className="flex items-center gap-2">
                          <button
                            onClick={() => {
                              if (it.kind === 'pdf') onOpenPdf(it.rel_path, 1);
                              else if (it.kind === 'kiwix') onNavigate('search_kiwix');
                              else if (it.kind === 'video') setViewer({ kind: 'video', title: it.title, rel_path: it.rel_path, url: it.href });
                              else window.open(it.href, '_blank');
                            }}
                            className="flex-1 rounded bg-[#f59e0b] py-1 font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                          >
                            {it.kind === 'pdf' ? (isEn ? 'Open PDF' : 'PDF Aç') :
                             it.kind === 'kiwix' ? (isEn ? 'Open in Kiwix' : 'Kiwix’te Aç') :
                             it.kind === 'video' ? (isEn ? 'Play Lesson' : 'Dersi Oynat') :
                             (isEn ? 'Open / Download EPUB' : 'EPUB İndir / Aç')}
                          </button>
                          <a href={it.href} download className="rounded border border-[#334155] px-2 py-1 text-[#cbd5e1] hover:border-[#38bdf8]">
                            <Download className="h-3.5 w-3.5" />
                          </a>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Quick Shortcuts & Mkdir Sidebar */}
          <div className="space-y-3 rounded-lg border border-[#334155] bg-[#111827] p-3 lg:col-span-3">
            <div className="text-xs font-bold text-[#f59e0b]">
              {isEn ? 'Quick Disk Locations' : 'Hızlı Disk Konumları'}
            </div>
            <div className="space-y-1 text-xs">
              {quickShortcuts.map(([dirPath, lbl]) => (
                <button
                  key={dirPath}
                  onClick={() => loadDir(dirPath)}
                  className={`w-full text-left rounded px-2.5 py-1.5 flex items-center gap-2 transition ${
                    curDir === dirPath ? 'bg-[#38bdf8]/20 text-[#7bd0ff] font-bold border border-[#38bdf8]/40' : 'text-[#cbd5e1] hover:bg-[#191f2f]'
                  }`}
                >
                  <Folder className="h-3.5 w-3.5 shrink-0 text-[#f59e0b]" />
                  <span className="truncate">{lbl}</span>
                </button>
              ))}
            </div>

            <div className="border-t border-[#1e293b] pt-3 space-y-2 text-xs">
              <div className="font-bold text-[#cbd5e1]">{isEn ? 'Create New Folder' : 'Yeni Klasör Oluştur'}</div>
              <div className="flex gap-1.5">
                <input
                  value={newDirName}
                  onChange={(e) => setNewDirName(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && handleMkdir()}
                  placeholder={isEn ? 'Folder name...' : 'Klasör adı...'}
                  className="flex-1 min-w-0 rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 text-[#f8fafc]"
                />
                <button onClick={handleMkdir} className="rounded bg-[#f59e0b] px-2.5 py-1.5 font-bold text-[#0b1120]" title={isEn ? 'Create' : 'Oluştur'}>
                  <FolderPlus className="h-4 w-4" />
                </button>
              </div>
            </div>
          </div>

          {/* Directory Table */}
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-9 space-y-3">
            <div className="flex flex-wrap items-center gap-1.5 border-b border-[#1e293b] pb-2.5 text-xs">
              <button
                onClick={() => loadDir(breadcrumbs.slice(0, -1).join('/'))}
                disabled={!curDir}
                className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#cbd5e1] disabled:opacity-40"
              >
                <ArrowLeft className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Up' : 'Üst'}
              </button>
              <button
                onClick={() => loadDir('')}
                className={`rounded px-2 py-1 font-mono ${!curDir ? 'bg-[#f59e0b]/20 text-[#ffc174] font-bold' : 'text-[#7bd0ff] hover:underline'}`}
              >
                DISK/
              </button>
              {breadcrumbs.map((seg, idx) => {
                const target = breadcrumbs.slice(0, idx + 1).join('/');
                return (
                  <span key={target} className="flex items-center gap-1">
                    <span className="text-[#64748b]">/</span>
                    <button
                      onClick={() => loadDir(target)}
                      className={`rounded px-1.5 py-0.5 font-mono ${idx === breadcrumbs.length - 1 ? 'bg-[#38bdf8]/20 text-[#7bd0ff] font-bold' : 'text-[#cbd5e1] hover:underline'}`}
                    >
                      {seg}
                    </button>
                  </span>
                );
              })}
            </div>

            <div className="max-h-[580px] overflow-y-auto divide-y divide-[#1e293b] rounded border border-[#1e293b] bg-[#0b1120]">
              {filteredEntries.map((item) => (
                <div key={item.rel_path} className="flex items-center justify-between gap-3 px-3 py-2.5 text-xs hover:bg-[#111827]">
                  <button
                    onClick={() => openEntry(item)}
                    className="flex items-center gap-2.5 min-w-0 flex-1 text-left"
                  >
                    {iconFor(item.kind)}
                    <span className={`truncate ${item.is_dir ? 'font-bold text-[#f8fafc]' : 'text-[#e2e8f0]'}`}>{item.name}</span>
                  </button>
                  <div className="flex items-center gap-2 shrink-0">
                    {!item.is_dir && (
                      <span className="font-mono text-[11px] text-[#94a3b8] w-20 text-right">{fmtSize(item.size)}</span>
                    )}
                    {!item.is_dir && (
                      <a
                        href={`/local-media/${encodeRel(item.rel_path)}`}
                        download={item.name}
                        className="rounded border border-[#334155] p-1 text-[#cbd5e1] hover:border-[#38bdf8]"
                        title={isEn ? 'Download' : 'İndir'}
                      >
                        <Download className="h-3.5 w-3.5" />
                      </a>
                    )}
                    <button
                      onClick={() => handleRename(item)}
                      className="rounded border border-[#334155] p-1 text-[#94a3b8] hover:border-[#38bdf8] hover:text-[#7bd0ff]"
                      title={isEn ? 'Rename' : 'Yeniden Adlandır'}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </button>
                    <button
                      onClick={() => handleDelete(item)}
                      className="rounded border border-[#334155] p-1 text-[#94a3b8] hover:border-[#ffdad6] hover:text-[#ffb4ab]"
                      title={isEn ? 'Delete' : 'Sil'}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              ))}
              {filteredEntries.length === 0 && (
                <div className="p-8 text-center text-xs text-[#94a3b8]">
                  {isEn ? 'This folder is empty. Upload files or create a subfolder above.' : 'Bu klasör boş. Yukarıdaki butonla dosya yükleyebilir veya sol menüden yeni klasör oluşturabilirsiniz.'}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

