import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle, BookmarkCheck, Check, CheckCircle2, ChevronDown, ChevronRight,
  Download, FileDown, FileUp, FolderOpen, Globe, HardDrive, MapPin, Pause, RefreshCw,
  RotateCcw, Search, Trash2, Usb, X
} from 'lucide-react';
import { useLang } from '../i18n';
import { RecoveryUsbPanel } from '../components/RecoveryUsbPanel';
import { DiskCloneUpdateDiagPanel } from '../components/DiskCloneUpdateDiagPanel';
import type { CatalogItem, DownloadTask, DriveInfo, PageId, SmartDownloadPlan, SystemSnapshot } from '../types';

type SubTab = 'detect' | 'catalog' | 'profiles' | 'remote' | 'recovery' | 'clone_diag';
type KitTier = '16g' | '32g' | '64g' | '128g' | '256g' | '512g' | '1024g' | 'max';
type DownloadMethod = 'direct' | 'torrent';

interface PresetSolution {
  tier: string;
  lang: string;
  real_usb_mb?: number;
  budget_mb: number;
  selected: string[];
  missing_ids: string[];
  total_mb: number;
  installed_mb: number;
  missing_mb: number;
  highlights: string[];
}

interface RemoteKiwixEntry {
  id: string;
  title: string;
  summary: string;
  category: string;
  language: string;
  name: string;
  flavour: string;
  updated: string;
  article_count: number;
  media_count: number;
  size_bytes: number;
  size_mb: number;
  url: string;
  filename: string;
  rel_path: string;
  installed: boolean;
}

function joinTargetPath(root: string, rel: string) {
  const cleanRoot = (root || '').replace(/[\\/]+$/, '');
  const usesWin = cleanRoot.includes('\\') || /^[A-Za-z]:/.test(cleanRoot);
  const sep = usesWin ? '\\' : '/';
  const cleanRel = rel.replace(/^[/\\]+/, '').split('/').join(sep);
  return cleanRoot ? `${cleanRoot}${sep}${cleanRel}` : cleanRel;
}

function fmtSize(mb: number) {
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GiB` : `${mb} MiB`;
}

function fmtGiB(mb: number) {
  // Biçimlendirilmiş kullanılabilir alan: binary GiB (1 GiB = 1024 MiB)
  return `${(mb / 1024).toFixed(1)} GiB`;
}

function tierRetailLabel(tier: string) {
  if (tier === '1024g') return '1 TB';
  if (tier === 'max') return 'MAX';
  return tier.replace('g', ' GB').toUpperCase();
}

function fmtBytes(b: number) {
  if (b >= 1073741824) return `${(b / 1073741824).toFixed(2)} GB`;
  return `${(b / 1048576).toFixed(1)} MB`;
}

const CAT_EN_MAP: Record<string, string> = {
  'Harita & Uydu': 'Maps & Satellite',
  'Kiwix Türkçe': 'Kiwix Turkish',
  'Kiwix TED & Konferans': 'Kiwix TED & Talks',
  'Tıp & Sağlık': 'Medicine & Health',
  'Biyomedikal & Botanik': 'BioMedical & Botany',
  'Hayatta Kalma & Tamir': 'Survival & Repair',
  'Bilim & Eğitim': 'Science & Education',
  'Ansiklopedi & Kitaplık': 'Encyclopedia & Library',
  'Yazılım & Teknoloji': 'Software & Tech',
  'PDF Kitaplık': 'PDF Library',
  'Yapay Zeka (AI)': 'Artificial Intelligence (AI)',
  'Yapay Zeka (GGUF)': 'AI Models (GGUF)',
  'Çeviri Dil Paketleri': 'Translation Language Packs',
  'Sistem & Motorlar': 'System & Engines',
  'Android APK': 'Android APK',
};

function localizeCat(cat: string, lang: 'tr' | 'en') {
  return lang === 'en' ? (CAT_EN_MAP[cat] || cat) : cat;
}

function shortRelHint(rel: string) {
  const parts = rel.split('/').filter(Boolean);
  return parts.length >= 2 ? `${parts[parts.length - 2]}/${parts[parts.length - 1]}` : rel;
}

type CatFilter = 'all' | 'map' | 'ai' | 'med' | 'kiwix' | 'surv' | 'sys';

function matchesCatFilter(cat: string, filter: CatFilter): boolean {
  if (filter === 'all') return true;
  if (filter === 'map') return cat === 'Harita & Uydu';
  if (filter === 'ai') return cat === 'Yapay Zeka (AI)' || cat === 'Yapay Zeka (GGUF)';
  if (filter === 'med') return cat === 'Tıp & Sağlık' || cat === 'Biyomedikal & Botanik';
  if (filter === 'kiwix') {
    return (
      cat === 'Kiwix Türkçe' ||
      cat === 'Kiwix TED & Konferans' ||
      cat === 'Bilim & Eğitim' ||
      cat === 'Ansiklopedi & Kitaplık'
    );
  }
  if (filter === 'surv') {
    return cat === 'Hayatta Kalma & Tamir' || cat === 'PDF Kitaplık' || cat === 'Yazılım & Teknoloji';
  }
  if (filter === 'sys') {
    return cat === 'Sistem & Motorlar' || cat === 'Çeviri Dil Paketleri' || cat === 'Android APK';
  }
  return true;
}

const WORLD_MAP_IDS = ['map_geonames_global', 'map_world_cities', 'map_emea_street'] as const;
const TR_MAP_IDS = ['map_tr_vec', 'map_tr_sat', 'map_tr_routes'] as const;

export function SetupWizard({
  snap,
  visible = true,
  initialLaunch,
  standalonePlanner = false,
  onNavigate,
  onRefresh,
}: {
  snap: SystemSnapshot;
  visible?: boolean;
  initialLaunch?: { tab?: SubTab; catFilter?: string; diagSub?: 'diag' | 'clone' | 'bundle'; focusPlanner?: boolean; nonce: number } | null;
  standalonePlanner?: boolean;
  onNavigate: (p: PageId) => void;
  onRefresh: (nextSnap?: SystemSnapshot) => void | Promise<void>;
}) {
  const { t, lang } = useLang();
  const [tab, setTab] = useState<SubTab>(() => (standalonePlanner ? 'catalog' : 'detect'));
  const [diagSub, setDiagSub] = useState<'diag' | 'clone' | 'bundle'>('diag');
  const [savedQueuePlan, setSavedQueuePlan] = useState<SmartDownloadPlan | null>(null);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [manualRoot, setManualRoot] = useState(snap.usb_root);
  const [createDir, setCreateDir] = useState(true);
  const [markerLabel, setMarkerLabel] = useState('SIGINAK_USB');
  const [diskMsg, setDiskMsg] = useState('');
  const [browsing, setBrowsing] = useState(false);

  const [catalog, setCatalog] = useState<CatalogItem[]>([]);
  const [tasks, setTasks] = useState<DownloadTask[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [catFilter, setCatFilter] = useState<CatFilter>('all');
  const [expanded, setExpanded] = useState<Set<string>>(
    new Set(['Harita & Uydu', 'Sistem & Motorlar', 'Yapay Zeka (AI)'])
  );

  // Live Kiwix OPDS Universe search (library.kiwix.org)
  const [remQ, setRemQ] = useState('');
  const [remCat, setRemCat] = useState('');
  const [remLang, setRemLang] = useState('');
  const [remStart, setRemStart] = useState(0);
  const [remPerPage, setRemPerPage] = useState(100);
  const [remLoading, setRemLoading] = useState(false);
  const [remErr, setRemErr] = useState('');
  const [remTotal, setRemTotal] = useState(0);
  const [remEntries, setRemEntries] = useState<RemoteKiwixEntry[]>([]);
  const [remLoadedOnce, setRemLoadedOnce] = useState(false);
  const [remLoadAllBusy, setRemLoadAllBusy] = useState(false);

  // Filters in catalog
  const [statusFilter, setStatusFilter] = useState<'missing' | 'all' | 'installed'>('all');
  const [langFilter, setLangFilter] = useState<'both' | 'tr' | 'en'>('both');
  const [kitLang, setKitLang] = useState<'both' | 'tr' | 'en'>('both');
  const [presetsMap, setPresetsMap] = useState<Record<string, PresetSolution>>({});
  const [kitNotice, setKitNotice] = useState('');
  const [activeKitSelection, setActiveKitSelection] = useState<{ tier: string; lang: string } | null>(null);
  const [searchQ, setSearchQ] = useState('');
  const [tier, setTier] = useState<KitTier>('128g');
  const [dlMethod, setDlMethod] = useState<DownloadMethod>('direct');
  const [dlStarting, setDlStarting] = useState(false);
  const [dlTargetRoot, setDlTargetRoot] = useState<string>(snap.usb_root);
  const [dlBrowseBusy, setDlBrowseBusy] = useState(false);
  const [smartPlan, setSmartPlan] = useState<SmartDownloadPlan | null>(null);
  const [nightMode, setNightMode] = useState(false);
  const [planBusy, setPlanBusy] = useState(false);
  const [torExportMsg, setTorExportMsg] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);
  const remAbortRef = useRef<AbortController | null>(null);

  useEffect(() => {
    setManualRoot(snap.usb_root);
    setDlTargetRoot(snap.usb_root);
    setSmartPlan(null);
    setSelected(new Set());
    setKitNotice('');
    setTorExportMsg('');
    setActiveKitSelection(null);
    setDlStarting(false);
    setSavedQueuePlan(null);
    fetch('/api/downloads/queue')
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => {
        if (j?.plan && (Array.isArray(j.plan.immediate_ids) || Array.isArray(j.plan.deferred_ids))) {
          setSavedQueuePlan(j.plan);
        } else {
          setSavedQueuePlan(null);
        }
      })
      .catch(() => {});
  }, [snap.usb_root]);

  useEffect(() => {
    if (!initialLaunch) return;
    if (initialLaunch.tab) setTab(initialLaunch.tab);
    if (initialLaunch.diagSub) setDiagSub(initialLaunch.diagSub);
    if (initialLaunch.catFilter) {
      const cf = initialLaunch.catFilter as CatFilter;
      setCatFilter(cf);
      setStatusFilter('all');
    }
    if (initialLaunch.focusPlanner) {
      setTimeout(() => {
        document.getElementById('smart-planner-box')?.scrollIntoView({ behavior: 'smooth', block: 'center' });
      }, 80);
    }
  }, [initialLaunch?.nonce]);

  const loadDrives = async () => {
    try {
      const r = await fetch('/api/usb/drives');
      const j = await r.json();
      setDrives(j.drives || []);
    } catch {}
  };

  const loadCatalog = async () => {
    try {
      const r = await fetch('/api/catalog');
      const j = await r.json();
      const items: CatalogItem[] = j.items || [];
      setCatalog(items);
      // Prune any item that became installed or is non-downloadable from selected set
      setSelected((prev) => {
        const next = new Set<string>();
        const valid = new Set(items.filter((i) => !(i.installed_on_target ?? i.installed) && i.downloadable).map((i) => i.id));
        for (const id of prev) {
          if (valid.has(id)) next.add(id);
        }
        return next;
      });
    } catch {}
  };

  const loadDownloads = async () => {
    try {
      const r = await fetch('/api/downloads');
      const j = await r.json();
      setTasks(j.tasks || []);
    } catch {}
    setDlStarting(false);
  };

  const loadPresets = async (lVal: 'both' | 'tr' | 'en') => {
    try {
      const r = await fetch(`/api/catalog/presets?lang=${lVal}`);
      const j = await r.json();
      if (Array.isArray(j.presets)) {
        const m: Record<string, PresetSolution> = {};
        for (const p of j.presets as PresetSolution[]) {
          m[p.tier] = p;
        }
        setPresetsMap(m);
      }
    } catch {}
  };

  useEffect(() => {
    setManualRoot(snap.usb_root);
    loadDrives();
    loadCatalog();
    loadDownloads();
    loadPresets(kitLang);
  }, [snap.usb_root]);

  useEffect(() => {
    const onRef = () => {
      loadDrives();
      loadCatalog();
      loadDownloads();
      loadPresets(kitLang);
    };
    window.addEventListener('siginak-refresh', onRef);
    return () => window.removeEventListener('siginak-refresh', onRef);
  }, [kitLang]);

  useEffect(() => {
    loadPresets(kitLang);
  }, [kitLang, snap.usb_root, catalog.length]);

  const hasActiveDl = useMemo(
    () => dlStarting || tasks.some((x) => x.status === 'queued' || x.status === 'downloading' || x.status === 'verifying'),
    [dlStarting, tasks]
  );

  useEffect(() => {
    if (!hasActiveDl && !visible) return;
    if (!hasActiveDl) return;
    const id = setInterval(() => {
      loadDownloads();
    }, 1000);
    return () => clearInterval(id);
  }, [hasActiveDl, visible]);

  useEffect(() => {
    if (tasks.some((x) => x.status === 'done')) {
      loadCatalog();
      onRefresh();
    }
  }, [tasks.filter((x) => x.status === 'done').length]);

  const applyUsbPath = async (targetPath: string, allowCreate = createDir) => {
    setDiskMsg('');
    const r = await fetch('/api/usb/root', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path: targetPath, create: allowCreate }),
    });
    const j = await r.json();
    if (j.ok) {
      const nextRoot = j.path || targetPath;
      setManualRoot(nextRoot);
      setDlTargetRoot(nextRoot);
      setSelected(new Set());
      setKitNotice('');
      setTorExportMsg('');
      setActiveKitSelection(null);
      setSmartPlan(null);
      setDiskMsg(
        lang === 'en'
          ? `Active disk switched cleanly to ${nextRoot} (clean per-disk state loaded).`
          : `Ana kurulum diski değiştirildi: ${nextRoot} (yeni disk için sıfırdan tarandı).`
      );
      await onRefresh(j.snapshot);
      await loadDrives();
      await loadCatalog();
      await loadDownloads();
      await loadPresets(kitLang);
    } else {
      setDiskMsg(`Error: ${j.error}`);
    }
  };

  const handleBrowseFolder = async () => {
    setBrowsing(true);
    setDiskMsg('');
    try {
      const r = await fetch('/api/usb/browse', { method: 'POST' });
      const j = await r.json();
      if (j.ok && j.path) {
        setManualRoot(j.path);
        await applyUsbPath(j.path, true);
      }
    } catch {}
    setBrowsing(false);
  };

  const handleCreateMarker = async () => {
    setDiskMsg('');
    const r = await fetch('/api/usb/mark', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path: manualRoot, label: markerLabel }),
    });
    const j = await r.json();
    if (j.ok) {
      setDiskMsg(
        lang === 'en'
          ? `Created SIGINAK_DISK.json marker & folders inside ${j.path}`
          : `Hazır disk işareti oluşturuldu: ${j.marker_file}`
      );
      await loadDrives();
      await loadCatalog();
      onRefresh();
    } else {
      setDiskMsg(`Error: ${j.error}`);
    }
  };

  const loadPresetAndOpenCatalog = async (tVal: typeof tier, lVal: typeof kitLang) => {
    setTier(tVal);
    setKitLang(lVal);
    setActiveKitSelection({ tier: tVal, lang: lVal });
    const r = await fetch(`/api/catalog/preset?tier=${tVal}&lang=${lVal}`);
    const j: PresetSolution = await r.json();
    const presetIds = new Set<string>(j.missing_ids || j.selected || []);
    const downloadableMissing = new Set<string>(
      catalog.filter((c) => presetIds.has(c.id) && c.downloadable && !c.installed).map((c) => c.id)
    );
    setSelected(downloadableMissing);
    setLangFilter('both');
    setStatusFilter(downloadableMissing.size > 0 ? 'missing' : 'all');
    const langText = lVal === 'both' ? 'TR + EN' : lVal === 'tr' ? (lang === 'en' ? 'Turkish Focus' : 'Türkçe Odaklı') : (lang === 'en' ? 'English Focus' : 'İngilizce Odaklı');
    setKitNotice(
      lang === 'en'
        ? `${tVal.toUpperCase()} (${langText}) Kit loaded • Total: ${fmtSize(j.total_mb || 0)} (${(j.selected || []).length} packs) • On Disk: ${fmtSize(j.installed_mb || 0)} • Missing to Download: ${fmtSize(j.missing_mb || 0)} (${downloadableMissing.size} items)`
        : `${tVal.toUpperCase()} (${langText}) Kiti yüklendi • Kit Toplamı: ${fmtSize(j.total_mb || 0)} (${(j.selected || []).length} paket) • Diskte Kurulu: ${fmtSize(j.installed_mb || 0)} • İndirilecek Eksik: ${fmtSize(j.missing_mb || 0)} (${downloadableMissing.size} dosya)`
    );
    setTab('catalog');
  };

  const startPresetDirect = async (tVal: typeof tier, lVal: typeof kitLang) => {
    setTier(tVal);
    setKitLang(lVal);
    setActiveKitSelection({ tier: tVal, lang: lVal });
    const r = await fetch(`/api/catalog/preset?tier=${tVal}&lang=${lVal}`);
    const j: PresetSolution = await r.json();
    const missIds = j.missing_ids || [];
    const missMb = j.missing_mb || 0;
    const availMb = Math.floor((snap.disk_free_gb - snap.disk_total_gb * 0.1) * 1024);
    if (missIds.length > 0 && snap.disk_total_gb > 0 && missMb > availMb) {
      const ok = window.confirm(
        lang === 'en'
          ? `Warning: Required download (~${fmtSize(missMb)}) exceeds free space keeping 10% safety margin (${fmtSize(Math.max(0, availMb))} available). Continue anyway?`
          : `Uyarı: İndirilecek paketler (~${fmtSize(missMb)}), %10 boş alan koruması sonrası kalan alandan (${fmtSize(Math.max(0, availMb))}) büyük. Yine de başlatılsın mı?`
      );
      if (!ok) return;
    }
    if (missIds.length > 0) {
      setDlStarting(true);
      await fetch('/api/downloads/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ids: missIds, kit_tier: tVal, kit_lang: lVal, download_method: dlMethod }),
      });
      loadDownloads();
      setKitNotice(
        lang === 'en'
          ? `${tVal.toUpperCase()} (${lVal.toUpperCase()}) download started (${missIds.length} missing items • ${fmtSize(missMb)}). SIGINAK_DISK.json will auto-seal when complete.`
          : `${tVal.toUpperCase()} (${lVal.toUpperCase()}) kurulumu başlatıldı (${missIds.length} eksik paket • ${fmtSize(missMb)}). Tamamlandığında SIGINAK_DISK.json otomatik mühürlenecek.`
      );
      setTab('catalog');
    } else {
      await fetch('/api/disk/seal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tier: tVal, lang: lVal }),
      });
      setDiskMsg(
        lang === 'en'
          ? `${tVal.toUpperCase()} (${lVal.toUpperCase()}) kit is 100% present & sealed in SIGINAK_DISK.json ✓`
          : `${tVal.toUpperCase()} (${lVal.toUpperCase()}) kiti diskte %100 kurulu ve SIGINAK_DISK.json olarak mühürlendi ✓`
      );
      onRefresh();
    }
  };

  const handleRepairRuntimes = async (includeKit = false) => {
    setDlStarting(true);
    const r = await fetch('/api/disk/repair-missing', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ include_kit: includeKit, download_method: dlMethod }),
    });
    const j = await r.json();
    loadDownloads();
    onRefresh();
    if (j?.started?.length) {
      setKitNotice(
        lang === 'en'
          ? `Started installing ${j.started.length} missing runtime/kit items without touching existing files.`
          : `Mevcut dosyalar korunarak ${j.started.length} eksik motor/paket indirmeye başlandı.`
      );
      setTab('catalog');
    }
  };

  const handleSealDisk = async () => {
    const r = await fetch('/api/disk/seal', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    const j = await r.json();
    if (j?.ok) {
      setDiskMsg(
        lang === 'en'
          ? `SIGINAK_DISK.json sealed (${(j.marker?.active_kit_tier || 'auto').toUpperCase()} • ${j.marker?.installed_count || 0} packages).`
          : `Disk manifesti mühürlendi: SIGINAK_DISK.json (${(j.marker?.active_kit_tier || 'oto').toUpperCase()} • ${j.marker?.installed_count || 0} paket).`
      );
      onRefresh();
    }
  };

  const handleRepairManifest = async () => {
    const r = await fetch('/api/disk/repair-manifest', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    const j = await r.json();
    if (j?.ok) {
      const added = Array.isArray(j.added_ids) ? j.added_ids.length : 0;
      const removed = Array.isArray(j.removed_stale_ids) ? j.removed_stale_ids.length : 0;
      const sha = String(j.marker?.manifest_sha256 || '').slice(0, 12);
      setDiskMsg(
        lang === 'en'
          ? `Manifest repaired ✓ (${j.marker?.installed_count || 0} active, +${added} detected, -${removed} stale removed, SHA:${sha})`
          : `SIGINAK_DISK.json onarıldı ✓ (${j.marker?.installed_count || 0} paket, +${added} yeni, -${removed} eski temizlendi, SHA:${sha})`
      );
      onRefresh();
    }
  };

  const selectAllMissing = () => {
    setSelected(new Set(filteredItems.filter((i) => i.downloadable && !(i.installed_on_target ?? i.installed)).map((i) => i.id)));
  };

  const ensureExtraArchiveRoot = async (targetPath: string) => {
    const clean = targetPath.trim();
    if (!clean || clean === snap.usb_root) return;
    const existing = snap.extra_archive_roots || [];
    if (existing.includes(clean)) return;
    try {
      await fetch('/api/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ extra_archive_roots: [...existing, clean] }),
      });
      await onRefresh();
    } catch {}
  };

  const browseDownloadTarget = async () => {
    setDlBrowseBusy(true);
    try {
      const r = await fetch('/api/usb/browse', { method: 'POST' });
      const j = await r.json();
      if (j.ok && j.path) {
        setDlTargetRoot(j.path);
      }
    } catch {}
    setDlBrowseBusy(false);
  };

  const startSelectedDownloads = async () => {
    const ids = Array.from(selected);
    if (!ids.length) return;
    const effectiveRoot = dlTargetRoot.trim() || snap.usb_root;
    const targetDrive = drives.find((d) => effectiveRoot === d.path || effectiveRoot.startsWith(`${d.path}/`) || effectiveRoot.startsWith(`${d.path}\\`));
    const freeGb = effectiveRoot === snap.usb_root ? snap.disk_free_gb : (targetDrive?.free_gb ?? snap.disk_free_gb);
    const totalGb = effectiveRoot === snap.usb_root ? snap.disk_total_gb : (targetDrive?.total_gb ?? 0);
    const availMb = totalGb > 0 ? Math.floor((freeGb - totalGb * 0.1) * 1024) : Number.MAX_SAFE_INTEGER;
    if (totalGb > 0 && missingSizeMb > availMb) {
      const ok = window.confirm(
        lang === 'en'
          ? `Selected packages (${fmtSize(missingSizeMb)}) exceed free space on ${effectiveRoot} after 10% safety reserve (${fmtSize(Math.max(0, availMb))}). Start anyway?`
          : `Seçili paketler (${fmtSize(missingSizeMb)}), ${effectiveRoot} üzerindeki %10 boş alan koruması sonrası kalan alandan (${fmtSize(Math.max(0, availMb))}) büyük. Yine de başlatılsın mı?`
      );
      if (!ok) return;
    }
    setDlStarting(true);
    await ensureExtraArchiveRoot(effectiveRoot);
    await fetch('/api/downloads/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ids,
        kit_tier: activeKitSelection?.tier,
        kit_lang: activeKitSelection?.lang,
        target_root: effectiveRoot !== snap.usb_root ? effectiveRoot : undefined,
        download_method: dlMethod,
        force_target: true,
      }),
    });
    loadDownloads();
  };

  const runSmartPlanner = async (autoStart = false) => {
    setPlanBusy(true);
    setTorExportMsg('');
    try {
      const ids = Array.from(selected);
      const effectiveRoot = dlTargetRoot.trim() || snap.usb_root;
      const r = await fetch('/api/downloads/plan', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          ids,
          target_root: effectiveRoot,
          night_mode: nightMode,
          save: true,
          auto_start: autoStart,
          download_method: dlMethod,
        }),
      });
      const j = await r.json();
      if (r.ok && j.ok) {
        setSmartPlan(j.plan);
        if (autoStart) loadDownloads();
      }
    } finally {
      setPlanBusy(false);
    }
  };

  const exportPortableTorrents = async () => {
    setTorExportMsg('');
    const ids = Array.from(selected);
    const r = await fetch('/api/downloads/export-torrents', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ids }),
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j?.ok) {
      const blob = new Blob([j.script_text || ''], { type: 'text/plain;charset=utf-8' });
      const u = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = u;
      a.download = 'siginak_indirme_listesi.txt';
      a.click();
      URL.revokeObjectURL(u);
      setTorExportMsg(
        lang === 'en'
          ? `Exported ${j.saved_torrents} .torrent files to ${j.dir} & downloaded siginak_indirme_listesi.txt!`
          : `${j.saved_torrents} adet .torrent dosyası ${j.dir} klasörüne kaydedildi ve siginak_indirme_listesi.txt indirildi!`
      );
    } else {
      setTorExportMsg(j?.error || 'Export error');
    }
  };

  const startSingleDownload = async (id: string) => {
    const effectiveRoot = dlTargetRoot.trim() || snap.usb_root;
    setDlStarting(true);
    await ensureExtraArchiveRoot(effectiveRoot);
    await fetch('/api/downloads/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ids: [id],
        target_root: effectiveRoot !== snap.usb_root ? effectiveRoot : undefined,
        download_method: dlMethod,
        force_target: true,
      }),
    });
    loadDownloads();
  };

  const pauseTask = async (id: string) => {
    await fetch('/api/downloads/pause', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    loadDownloads();
  };

  const cancelTask = async (id: string) => {
    await fetch('/api/downloads/cancel', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    loadDownloads();
  };

  const retryTask = async (id: string) => {
    await fetch('/api/downloads/retry', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    loadDownloads();
  };

  const retryAllErrors = async () => {
    const errIds = tasks.filter((t) => t.status === 'error' || t.status === 'paused').map((t) => t.id);
    if (!errIds.length) return;
    const effectiveRoot = dlTargetRoot.trim() || snap.usb_root;
    await fetch('/api/downloads/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ids: errIds,
        target_root: effectiveRoot !== snap.usb_root ? effectiveRoot : undefined,
        download_method: dlMethod,
        force_target: true,
      }),
    });
    loadDownloads();
  };

  const clearFinishedQueue = async () => {
    await fetch('/api/downloads/clear', { method: 'POST' });
    loadDownloads();
  };

  const revealInFolder = async (relPath: string) => {
    try {
      await fetch('/api/fs/reveal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rel_path: relPath }),
      });
    } catch {}
  };

  const searchRemoteKiwix = async (override?: { q?: string; cat?: string; lang?: string; start?: number; count?: number; append?: boolean }) => {
    const qVal = override?.q !== undefined ? override.q : remQ;
    const cVal = override?.cat !== undefined ? override.cat : remCat;
    const lVal = override?.lang !== undefined ? override.lang : remLang;
    const sVal = override?.start !== undefined ? override.start : 0;
    const cntVal = override?.count !== undefined ? override.count : remPerPage;
    if (override?.q !== undefined) setRemQ(override.q);
    if (override?.cat !== undefined) setRemCat(override.cat);
    if (override?.lang !== undefined) setRemLang(override.lang);
    if (override?.count !== undefined) setRemPerPage(override.count);
    if (!override?.append) setRemStart(sVal);
    setRemLoading(true);
    setRemErr('');
    setRemLoadedOnce(true);
    if (typeof navigator !== 'undefined' && navigator.onLine === false) {
      setRemErr(lang === 'en' ? 'You are currently offline. Live Kiwix OPDS search requires an active internet connection.' : 'Şu an çevrimdışısınız. Canlı Kiwix OPDS kataloğu için internet bağlantısı gerekir.');
      setRemLoading(false);
      return;
    }
    try {
      const sp = new URLSearchParams();
      if (qVal.trim()) sp.set('q', qVal.trim());
      if (cVal.trim()) sp.set('category', cVal.trim());
      if (lVal.trim()) sp.set('lang', lVal.trim());
      sp.set('start', String(Math.max(0, sVal)));
      sp.set('count', String(cntVal));
      const r = await fetch(`/api/catalog/kiwix-remote?${sp.toString()}`);
      const j = await r.json();
      if (!r.ok || j.ok === false) {
        setRemErr(j.error || (lang === 'en' ? 'Could not reach live Kiwix OPDS catalog.' : 'Çevrimiçi Kiwix kataloguna ulaşılamadı.'));
        if (!override?.append) setRemEntries([]);
      } else {
        setRemTotal(j.total_results || 0);
        const incoming: RemoteKiwixEntry[] = j.entries || [];
        if (override?.append) {
          setRemEntries((prev) => {
            const seen = new Set(prev.map((x) => x.id));
            return [...prev, ...incoming.filter((x) => !seen.has(x.id))];
          });
        } else {
          setRemEntries(incoming);
        }
      }
    } catch (e: any) {
      setRemErr(String(e?.message || e || (lang === 'en' ? 'Connection error' : 'Bağlantı hatası')));
    }
    setRemLoading(false);
  };

  const stopLoadAllRemaining = () => {
    try { remAbortRef.current?.abort(); } catch {}
    remAbortRef.current = null;
    setRemLoadAllBusy(false);
  };

  const loadAllRemainingPages = async () => {
    if (remLoadAllBusy || remLoading || remEntries.length >= remTotal) return;
    if (typeof navigator !== 'undefined' && navigator.onLine === false) {
      setRemErr(lang === 'en' ? 'You are offline.' : 'İnternet bağlantısı yok.');
      return;
    }
    const ac = new AbortController();
    remAbortRef.current = ac;
    setRemLoadAllBusy(true);
    setRemErr('');
    try {
      const seen = new Set(remEntries.map((x) => x.id));
      const acc = [...remEntries];
      let nextStart = remStart + remEntries.length;
      const batchSize = 200;
      const hardCap = Math.min(remTotal, 1200);
      while (nextStart < hardCap && !ac.signal.aborted) {
        const sp = new URLSearchParams();
        if (remQ.trim()) sp.set('q', remQ.trim());
        if (remCat.trim()) sp.set('category', remCat.trim());
        if (remLang.trim()) sp.set('lang', remLang.trim());
        sp.set('start', String(nextStart));
        sp.set('count', String(batchSize));
        const r = await fetch(`/api/catalog/kiwix-remote?${sp.toString()}`, { signal: ac.signal });
        const j = await r.json();
        const batch: RemoteKiwixEntry[] = j?.entries || [];
        if (!batch.length) break;
        for (const item of batch) {
          if (!seen.has(item.id)) {
            seen.add(item.id);
            acc.push(item);
          }
        }
        setRemEntries([...acc]);
        nextStart += batch.length;
      }
    } catch (e: any) {
      if (e?.name !== 'AbortError') setRemErr(String(e?.message || e));
    }
    remAbortRef.current = null;
    setRemLoadAllBusy(false);
  };

  const startRemoteDownload = async (entry: RemoteKiwixEntry) => {
    setDlStarting(true);
    await fetch('/api/downloads/start-remote', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        title: entry.title,
        url: entry.url,
        filename: entry.filename,
        category: entry.category,
        lang: entry.language,
        size_mb: entry.size_mb,
        download_method: dlMethod,
      }),
    });
    loadDownloads();
  };

  useEffect(() => {
    if (tab === 'remote' && !remLoadedOnce) {
      searchRemoteKiwix();
    }
  }, [tab]);

  const filteredItems = useMemo(() => {
    return catalog.filter((it) => {
      if (!matchesCatFilter(it.category, catFilter)) return false;
      const onTarget = it.installed_on_target ?? it.installed;
      if (statusFilter === 'missing' && (onTarget || !it.downloadable)) return false;
      if (statusFilter === 'installed' && !it.installed) return false;
      if (langFilter === 'tr' && it.lang !== 'tr' && it.lang !== 'tr-en' && it.lang !== 'all') return false;
      if (langFilter === 'en' && it.lang !== 'en' && it.lang !== 'tr-en' && it.lang !== 'all') return false;
      if (searchQ.trim()) {
        const s = searchQ.toLowerCase();
        if (!it.name.toLowerCase().includes(s) && !it.description.toLowerCase().includes(s) && !it.rel_path.toLowerCase().includes(s)) return false;
      }
      return true;
    });
  }, [catalog, catFilter, statusFilter, langFilter, searchQ]);

  const trMapItems = useMemo(
    () => catalog.filter((c) => (TR_MAP_IDS as readonly string[]).includes(c.id)),
    [catalog]
  );
  const missingTrMapItems = useMemo(
    () => trMapItems.filter((c) => !(c.installed_on_target ?? c.installed)),
    [trMapItems]
  );
  const downloadableMissingTrMapItems = useMemo(
    () => missingTrMapItems.filter((c) => c.downloadable),
    [missingTrMapItems]
  );
  const missingTrMapMb = useMemo(
    () => downloadableMissingTrMapItems.reduce((acc, c) => acc + c.size_mb, 0),
    [downloadableMissingTrMapItems]
  );

  const worldMapItems = useMemo(
    () => catalog.filter((c) => (WORLD_MAP_IDS as readonly string[]).includes(c.id)),
    [catalog]
  );
  const missingWorldMapItems = useMemo(
    () => worldMapItems.filter((c) => !(c.installed_on_target ?? c.installed) && c.downloadable),
    [worldMapItems]
  );
  const missingWorldMapMb = useMemo(
    () => missingWorldMapItems.reduce((acc, c) => acc + c.size_mb, 0),
    [missingWorldMapItems]
  );

  const grouped = useMemo(() => {
    const m = new Map<string, CatalogItem[]>();
    for (const it of filteredItems) {
      if (!m.has(it.category)) m.set(it.category, []);
      m.get(it.category)!.push(it);
    }
    return Array.from(m.entries());
  }, [filteredItems]);

  const selectedItemsList = catalog.filter((c) => selected.has(c.id) && !(c.installed_on_target ?? c.installed) && c.downloadable);
  const missingSizeMb = selectedItemsList.reduce((acc, c) => acc + c.size_mb, 0);

  const exportPack = () => {
    const payload = {
      name: `Siginak-${tier}-${langFilter}`,
      tier,
      lang: langFilter,
      items: Array.from(selected),
      created: new Date().toISOString(),
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `siginak-kit-${tier}.siginakpack`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  const importPack = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = '';
    if (!f) return;
    try {
      const obj = JSON.parse(await f.text());
      if (Array.isArray(obj.items)) {
        const valid = new Set(catalog.filter((c) => c.downloadable && !c.installed).map((c) => c.id));
        setSelected(new Set(obj.items.filter((x: string) => valid.has(x))));
        setTab('catalog');
      }
    } catch {}
  };

  const taskById = useMemo(() => new Map(tasks.map((tk) => [tk.id, tk])), [tasks]);

  const sortedTasks = useMemo(() => {
    const rank = (s: string) =>
      s === 'downloading' ? 0 : s === 'verifying' ? 1 : s === 'queued' ? 2 : s === 'paused' ? 3 : s === 'error' ? 4 : 5;
    return [...tasks].sort((a, b) => {
      const ra = rank(a.status);
      const rb = rank(b.status);
      if (ra !== rb) return ra - rb;
      return (b.speed_mbps || 0) - (a.speed_mbps || 0) || b.downloaded_bytes - a.downloaded_bytes;
    });
  }, [tasks]);

  const renderRemotePagination = (showBulkButtons: boolean) => {
    if (remTotal <= 0) return null;
    const totalPages = Math.max(1, Math.ceil(remTotal / remPerPage));
    const currentPage = Math.floor(remStart / remPerPage) + 1;
    const pageNums: number[] = [];
    const winStart = Math.max(1, currentPage - 3);
    const winEnd = Math.min(totalPages, currentPage + 3);
    for (let p = winStart; p <= winEnd; p++) pageNums.push(p);
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#334155] bg-[#111827] px-3 py-2 text-xs">
        <div className="font-mono text-[11px] text-[#cbd5e1]">
          {lang === 'en' ? 'Showing:' : 'Gösterilen:'} <b className="text-[#7bd0ff]">{remStart + 1}–{Math.min(remTotal, remStart + remEntries.length)}</b> / {lang === 'en' ? 'Total' : 'Toplam'} <b className="text-[#ffc174]">{remTotal.toLocaleString(lang === 'en' ? 'en-US' : 'tr-TR')}</b> ZIM
          <span className="ml-2 text-[#94a3b8]">({lang === 'en' ? 'Page' : 'Sayfa'} {currentPage}/{totalPages})</span>
        </div>
        <div className="flex flex-wrap items-center gap-1 font-mono text-[11px]">
          <button
            disabled={remLoading || currentPage <= 1}
            onClick={() => searchRemoteKiwix({ start: 0 })}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#cbd5e1] disabled:opacity-35 hover:border-[#38bdf8]"
          >
            {lang === 'en' ? '« First' : '« İlk'}
          </button>
          <button
            disabled={remLoading || currentPage <= 1}
            onClick={() => searchRemoteKiwix({ start: Math.max(0, remStart - remPerPage) })}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#cbd5e1] disabled:opacity-35 hover:border-[#38bdf8]"
          >
            {lang === 'en' ? '‹ Prev' : '‹ Önceki'}
          </button>
          {pageNums.map((p) => (
            <button
              key={p}
              disabled={remLoading}
              onClick={() => searchRemoteKiwix({ start: (p - 1) * remPerPage })}
              className={`rounded border px-2.5 py-1 ${p === currentPage ? 'border-[#f59e0b] bg-[#f59e0b] font-bold text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'}`}
            >
              {p}
            </button>
          ))}
          <button
            disabled={remLoading || remStart + remPerPage >= remTotal}
            onClick={() => searchRemoteKiwix({ start: remStart + remPerPage })}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#cbd5e1] disabled:opacity-35 hover:border-[#38bdf8]"
          >
            {lang === 'en' ? 'Next ›' : 'Sonraki ›'}
          </button>
          <button
            disabled={remLoading || currentPage >= totalPages}
            onClick={() => searchRemoteKiwix({ start: (totalPages - 1) * remPerPage })}
            className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1 text-[#cbd5e1] disabled:opacity-35 hover:border-[#38bdf8]"
          >
            {lang === 'en' ? 'Last »' : 'Son »'}
          </button>
          {showBulkButtons && remStart + remEntries.length < remTotal && (
            <button
              disabled={remLoading || remLoadAllBusy}
              onClick={() => searchRemoteKiwix({ start: remStart + remEntries.length, count: 200, append: true })}
              className="ml-1 rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-[#7bd0ff] hover:bg-[#38bdf8] hover:text-[#0b1120] disabled:opacity-40"
            >
              {lang === 'en' ? 'Load +200' : '+200 Yükle'}
            </button>
          )}
          {showBulkButtons && remEntries.length < Math.min(remTotal, 1200) && (
            remLoadAllBusy ? (
              <button
                onClick={stopLoadAllRemaining}
                className="rounded border border-[#ef4444]/60 bg-[#93000a]/60 px-2.5 py-1 text-[#ffb4ab] hover:bg-[#dc2626] hover:text-white"
              >
                {lang === 'en' ? 'Stop Loading' : 'Durdur'}
              </button>
            ) : (
              <button
                disabled={remLoading}
                onClick={loadAllRemainingPages}
                className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1 text-[#56e5a9] hover:bg-[#10b981] hover:text-[#0b1120] disabled:opacity-40"
              >
                {lang === 'en' ? 'Load All to List' : 'Hepsini Listeye Aç'}
              </button>
            )
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="space-y-4">
      {/* Header + Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[#334155] bg-[#111827] p-4">
        <div>
          <h2 className="text-base font-bold text-[#f8fafc]">
            {standalonePlanner
              ? (lang === 'en' ? 'Smart Download Planner & Portable .torrent Export' : 'Akıllı İndirme Planlayıcı & Taşınabilir .torrent Dışa Aktarma')
              : t.setup.title}
          </h2>
          <p className="text-xs text-[#94a3b8]">
            {standalonePlanner
              ? (lang === 'en'
                  ? 'Select archives on the left, calculate space-safe survival priority fit order on the right, resume night queues, or export .torrent bundles.'
                  : 'Soldan dilediğiniz arşivleri işaretleyin; sağda disk boşluğuna göre öncelik sırasını hesaplayın, gece modunda sürdürün veya başka PC için .torrent paketi alın.')
              : t.setup.subtitle}
          </p>
        </div>
        {!standalonePlanner && (
          <div className="flex flex-wrap gap-1.5">
            {([
              ['detect', t.setup.tabs.detect],
              ['catalog', t.setup.tabs.catalog],
              ['profiles', t.setup.tabs.profiles],
              ['remote', t.setup.tabs.remote],
              ['recovery', lang === 'en' ? '5. Rescue USB (Ventoy)' : '5. Kurtarma USB (Ventoy)'],
              ['clone_diag', lang === 'en' ? '6. Clone, Sign & Diagnostics' : '6. Klonlama, İmza & Teşhis'],
            ] as [SubTab, string][]).map(([id, label]) => (
              <button
                key={id}
                onClick={() => setTab(id)}
                className={`rounded border px-3 py-1.5 text-xs font-semibold transition ${
                  tab === id
                    ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]'
                    : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Active Target Disk Bar + Quick USB Switcher (Visible on every Setup tab) */}
      {(() => {
        const altUsbs = drives.filter((d) => !d.is_active && d.removable);
        return (
          <div className="rounded-lg border border-[#334155] bg-[#0b1120] px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex flex-wrap items-center gap-2 min-w-0">
              <HardDrive className="h-4 w-4 text-[#10b981] shrink-0" />
              <span className="text-[#94a3b8] font-semibold">
                {lang === 'en' ? 'Active Installation Disk:' : 'Aktif Ana Kurulum Diski:'}
              </span>
              <span className="font-mono font-bold text-[#7bd0ff] truncate max-w-[380px]" title={snap.usb_root}>
                {snap.usb_root}
              </span>
              <span className="rounded border border-[#10b981]/40 bg-[#10b981]/10 px-2 py-0.5 font-mono text-[10px] text-[#56e5a9]">
                {snap.disk_free_gb.toFixed(1)} / {snap.disk_total_gb.toFixed(1)} GiB {lang === 'en' ? 'free' : 'boş'}
              </span>
            </div>
            {altUsbs.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5">
                {altUsbs.map((u) => (
                  <button
                    key={u.path}
                    type="button"
                    onClick={() => applyUsbPath(u.path, true)}
                    className="inline-flex items-center gap-1.5 rounded-md border border-[#f59e0b]/60 bg-[#f59e0b]/15 px-2.5 py-1 text-[11px] font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120] transition"
                    title={lang === 'en' ? 'Switch main setup target to this USB and scan cleanly' : 'Bu USB belleği ana kurulum diski yap ve sıfırdan başlat'}
                  >
                    <Usb className="h-3.5 w-3.5" />
                    <span>{lang === 'en' ? `Switch to ${u.path} (${u.free_gb} GiB)` : `Bu Diske Geç: ${u.path} (${u.free_gb} GiB)`}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        );
      })()}

      {diskMsg && (
        <div className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 px-4 py-2 font-mono text-xs text-[#7bd0ff] flex items-center justify-between">
          <span>{diskMsg}</span>
          <button onClick={() => setDiskMsg('')}><X className="h-3.5 w-3.5" /></button>
        </div>
      )}

      {/* TAB 1: Drive Auto-Detection, Native Folder Picker & Disk Marker */}
      {tab === 'detect' && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
            {/* Detected Drives Cards */}
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-7">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
                  <HardDrive className="h-4 w-4 text-[#38bdf8]" />
                  <span>{t.setup.drivesTitle}</span>
                </div>
                <div className="flex gap-2">
                  <button
                    onClick={handleBrowseFolder}
                    disabled={browsing}
                    className="rounded border border-[#f59e0b]/60 bg-[#f59e0b] px-3 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                  >
                    <FolderOpen className="inline h-3.5 w-3.5 mr-1" />{t.setup.browseBtn}
                  </button>
                  <button
                    onClick={loadDrives}
                    className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#cbd5e1] hover:border-[#38bdf8]"
                    title={t.setup.drivesRefresh}
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                {drives.map((d) => (
                  <button
                    key={d.path}
                    onClick={() => {
                      setManualRoot(d.path);
                      applyUsbPath(d.path, true);
                    }}
                    className={`rounded-lg border p-3 text-left transition ${
                      d.is_active
                        ? 'border-[#10b981] bg-[#10b981]/10'
                        : 'border-[#334155] bg-[#0b1120] hover:border-[#38bdf8]'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-xs font-bold text-[#f8fafc] flex items-center gap-1.5">
                        {d.removable ? <Usb className="h-3.5 w-3.5 text-[#f59e0b] shrink-0" /> : <HardDrive className="h-3.5 w-3.5 text-[#38bdf8] shrink-0" />}
                        {d.label}
                      </span>
                      {d.is_active && (
                        <span className="rounded bg-[#10b981] px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#0b1120]">
                          {t.setup.usbBadgeActive}
                        </span>
                      )}
                    </div>
                    <div className="mt-1 truncate font-mono text-[11px] text-[#7bd0ff]">{d.path}</div>
                    <div className="mt-2 flex flex-wrap items-center gap-1.5 font-mono text-[10px]">
                      {d.total_gb > 0 && (
                        <span className="text-[#94a3b8]">{d.free_gb} / {d.total_gb} GB {d.fs}</span>
                      )}
                      {d.win_compat === 'full' && (
                        <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-1.5 py-0.5 text-[#56e5a9]">
                          {lang === 'en' ? 'Linux+Win ✓' : 'Linux+Win ✓'}
                        </span>
                      )}
                      {d.win_compat === 'linux_only' && (
                        <span className="rounded border border-[#ef4444]/60 bg-[#7f1d1d]/40 px-1.5 py-0.5 text-[#fecaca]" title={lang === 'en' ? 'Windows File Explorer cannot read ext4/btrfs! Use exFAT.' : 'Windows Dosya Gezgini ext4/btrfs göremez! Hem Linux hem Windows için exFAT kullanın.'}>
                          {lang === 'en' ? '⚠ Hidden in Win' : '⚠ Windows Görmez'}
                        </span>
                      )}
                      {d.win_compat === 'fat32_4gb_limit' && (
                        <span className="rounded border border-[#f59e0b]/60 bg-[#f59e0b]/15 px-1.5 py-0.5 text-[#ffc174]">
                          {lang === 'en' ? '⚠ 4GB FAT32 Limit' : '⚠ 4GB Limit (FAT32)'}
                        </span>
                      )}
                      {(d.has_linux_launcher || d.has_windows_launcher) && (
                        <span className="rounded border border-[#334155] bg-[#1e293b] px-1.5 py-0.5 text-[#cbd5e1]">
                          {[d.has_linux_launcher ? 'Linux' : '', d.has_windows_launcher ? 'Win.exe' : ''].filter(Boolean).join('+')}
                        </span>
                      )}
                      {d.has_marker && (
                        <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-1.5 py-0.5 text-[#56e5a9]">
                          {t.setup.usbBadgeMarker}
                        </span>
                      )}
                      {d.has_data && (
                        <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-1.5 py-0.5 text-[#7bd0ff]">
                          {t.setup.usbBadgeData}
                        </span>
                      )}
                    </div>
                  </button>
                ))}
              </div>

              {/* Manual path apply */}
              <div className="border-t border-[#1e293b] pt-3 space-y-2">
                <label className="block text-[11px] font-semibold text-[#94a3b8]">{t.setup.manualPathLabel}</label>
                <div className="flex gap-2">
                  <input
                    value={manualRoot}
                    onChange={(e) => setManualRoot(e.target.value)}
                    className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-3 py-2 font-mono text-xs text-[#f8fafc]"
                  />
                  <button
                    onClick={() => applyUsbPath(manualRoot, createDir)}
                    className="rounded border border-[#38bdf8] bg-[#38bdf8]/15 px-4 py-2 text-xs font-bold text-[#7bd0ff] hover:bg-[#38bdf8] hover:text-[#0b1120]"
                  >
                    {t.setup.applyPathBtn}
                  </button>
                </div>
                <label className="inline-flex items-center gap-2 text-[11px] text-[#94a3b8] cursor-pointer">
                  <input type="checkbox" checked={createDir} onChange={(e) => setCreateDir(e.target.checked)} className="accent-[#f59e0b]" />
                  <span>{lang === 'en' ? 'Create folder automatically if it does not exist' : 'Klasör yoksa otomatik oluştur'}</span>
                </label>
              </div>
            </div>

            {/* Disk Marker Creator + Target Summary */}
            <div className="space-y-4 lg:col-span-5">
              <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-2 font-bold text-sm text-[#f8fafc]">
                    <BookmarkCheck className="h-4 w-4 text-[#f59e0b]" />
                    <span>{t.setup.markerCardTitle}</span>
                  </div>
                  <span className={`rounded px-2 py-0.5 font-mono text-[10px] font-bold ${
                    snap.marker_present ? 'bg-[#10b981]/20 text-[#56e5a9]' : 'bg-[#f59e0b]/20 text-[#ffc174]'
                  }`}>
                    {snap.marker_present ? t.setup.markerPresent : t.setup.markerMissing}
                  </span>
                </div>
                <p className="text-xs text-[#94a3b8] leading-relaxed">{t.setup.markerDesc}</p>
                <div className="flex gap-2">
                  <input
                    value={markerLabel}
                    onChange={(e) => setMarkerLabel(e.target.value)}
                    placeholder={t.setup.markerLabelPh}
                    className="flex-1 rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs text-[#f8fafc]"
                  />
                </div>
                <button
                  onClick={handleCreateMarker}
                  className="w-full rounded bg-[#10b981] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#34d399]"
                >
                  {t.setup.markerCreateBtn}
                </button>
              </div>

              <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
                <div className="font-bold text-sm text-[#f8fafc]">{t.setup.summaryTitle}</div>
                <div className="space-y-1.5 text-xs">
                  {[
                    ['Kiwix ZIM', `${snap.zim_count}`, snap.zim_count > 0],
                    ['Kiwix Serve (Lin/Win)', snap.runtime?.has_kiwix_lin && snap.runtime?.has_kiwix_win ? 'OK ✓' : (lang === 'en' ? 'MISSING' : 'EKSİK'), !!(snap.runtime?.has_kiwix_lin && snap.runtime?.has_kiwix_win)],
                    ['KoboldCpp AI (Lin/Win)', snap.runtime?.has_kobold_lin && snap.runtime?.has_kobold_win ? 'OK ✓' : (lang === 'en' ? 'MISSING' : 'EKSİK'), !!(snap.runtime?.has_kobold_lin && snap.runtime?.has_kobold_win)],
                    ['Python 3.12+OCR (Lin/Win)', snap.runtime?.has_python_lin && snap.runtime?.has_python_win ? 'OK ✓' : (lang === 'en' ? 'MISSING' : 'EKSİK'), !!(snap.runtime?.has_python_lin && snap.runtime?.has_python_win)],
                    ['OCR Tessdata (TR/EN+)', snap.runtime?.has_tessdata ? 'OK ✓' : (lang === 'en' ? 'MISSING' : 'EKSİK'), !!snap.runtime?.has_tessdata],
                    ['PDF Library', `${snap.pdf_count}`, snap.pdf_count > 0],
                    ['AI Models (GGUF)', `${snap.models.length}`, snap.models.length > 0],
                    ['Maps (Vec / Sat / Route)', `${snap.has_vector_pmtiles ? 'V' : '-'} • ${snap.has_sat_pmtiles ? 'S' : '-'} • ${snap.has_route_graph ? 'R' : '-'}`, snap.has_vector_pmtiles],
                    ['Argos EN↔TR', snap.runtime?.has_argos_models ? 'OK ✓' : (lang === 'en' ? 'MISSING' : 'EKSİK'), !!snap.runtime?.has_argos_models],
                  ].map(([k, v, ok]) => (
                    <div key={String(k)} className="flex justify-between border-b border-[#1e293b] pb-1">
                      <span className="text-[#94a3b8]">{k}</span>
                      <span className={ok ? 'font-mono text-[#56e5a9]' : 'font-mono text-[#fbbf24]'}>{v}</span>
                    </div>
                  ))}
                </div>
                {(snap.runtime?.missing_runtime_ids?.length || 0) > 0 ? (
                  <button
                    onClick={() => handleRepairRuntimes(false)}
                    className="w-full rounded bg-[#ef4444]/90 py-2 text-xs font-bold text-white hover:bg-[#ef4444]"
                  >
                    <Download className="inline h-3.5 w-3.5 mr-1" />
                    {lang === 'en'
                      ? `Install Missing Engines Only (~${snap.runtime.missing_runtime_mb} MB)`
                      : `Eksik Sistem Motorlarını Kur (~${snap.runtime.missing_runtime_mb} MB)`}
                  </button>
                ) : (
                  <button
                    onClick={handleSealDisk}
                    className="w-full rounded border border-[#10b981]/50 bg-[#10b981]/15 py-1.5 text-xs font-bold text-[#56e5a9] hover:bg-[#10b981]/25"
                  >
                    <BookmarkCheck className="inline h-3.5 w-3.5 mr-1" />
                    {snap.runtime?.kit_completed
                      ? (lang === 'en' ? `Disk Sealed ✓ (${(snap.runtime.kit_tier || 'auto').toUpperCase()})` : `Disk Mühürlü ✓ (${(snap.runtime.kit_tier || 'oto').toUpperCase()})`)
                      : (lang === 'en' ? 'Verify & Seal SIGINAK_DISK.json Manifest' : 'SIGINAK_DISK.json Manifestini Doğrula & Mühürle')}
                  </button>
                )}
                <button
                  onClick={handleRepairManifest}
                  className="w-full rounded border border-[#38bdf8]/40 bg-[#38bdf8]/10 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/20"
                >
                  <RefreshCw className="inline h-3.5 w-3.5 mr-1" />
                  {lang === 'en' ? 'Repair & Re-index SIGINAK_DISK.json' : 'SIGINAK_DISK.json Tamir Et & Yeniden İndeksle'}
                </button>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 pt-1">
                  <button
                    onClick={() => setTab('catalog')}
                    className="rounded border border-[#f59e0b] bg-[#f59e0b]/15 py-2 text-xs font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120]"
                  >
                    {t.setup.goCatalogBtn}
                  </button>
                  <button
                    onClick={() => onNavigate('dashboard')}
                    className="rounded bg-[#f59e0b] py-2 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                  >
                    {t.setup.goPortalBtn}
                  </button>
                </div>
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-3 text-[11px] text-[#94a3b8] leading-relaxed space-y-2">
                  <div>
                    <b className="text-[#7bd0ff]">
                      {lang === 'en' ? 'Open-Source Disk & Custom Maps:' : 'Boş Disk & Özelleştirilebilir Açık Kaynak Arşiv:'}
                    </b>{' '}
                    {lang === 'en'
                      ? 'If your disk is empty, pick any 16–512 GB kit or custom open-source ZIM/PDF/AI downloads from Catalog. To use your own offline vector/satellite map, place OSM/Protomaps .pmtiles files under 02_HARITALAR_VE_POI/Web_Harita/data/, or drop HTML mini-sites/videos/documents into 09_OZEL_ARSIV.'
                      : 'Diskiniz boşsa Katalog’dan dilediğiniz ZIM, PDF ve AI dosyalarını seçip indirebilirsiniz. Bu açık kaynaklı yapıda kendi özel haritanızı (Protomaps / OpenStreetMap .pmtiles) 02_HARITALAR_VE_POI/Web_Harita/data/ altına, HTML siteler/videolar/dokümanları da 09_OZEL_ARSIV içine ekleyip uygulama içinden açabilirsiniz.'}
                  </div>
                  <button
                    onClick={() => onNavigate('vault_explorer')}
                    className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-3 py-1 font-semibold text-[#7bd0ff]"
                  >
                    {lang === 'en' ? 'Open Custom Archive & Site Explorer →' : 'Özel Arşiv & Site Gezginini Aç →'}
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 2: Download Catalog & Queue */}
      {tab === 'catalog' && (
        <div className="space-y-4">
          {/* Top Selection & Filter Toolbar */}
          <div className="rounded-xl border border-[#334155]/80 bg-[#111827] p-3.5 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5 text-xs">
                {([
                  ['all', t.setup.dlAllItems],
                  ['missing', t.setup.dlOnlyMissing],
                  ['installed', t.setup.dlOnlyInstalled],
                ] as const).map(([f, lbl]) => (
                  <button
                    key={f}
                    onClick={() => setStatusFilter(f)}
                    className={`rounded-md border px-2.5 py-1 font-semibold transition ${
                      statusFilter === f ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1] hover:border-[#38bdf8]'
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
                <span className="mx-0.5 text-[#334155]">|</span>
                {([
                  ['both', 'TR+EN'],
                  ['tr', 'TR'],
                  ['en', 'EN'],
                ] as const).map(([l, lbl]) => (
                  <button
                    key={l}
                    onClick={() => setLangFilter(l)}
                    className={`rounded-md border px-2.5 py-1 font-mono text-[11px] transition ${
                      langFilter === l ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8] hover:border-[#38bdf8]'
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                <div className="relative">
                  <Search className="h-3.5 w-3.5 text-[#64748b] absolute left-2.5 top-2" />
                  <input
                    value={searchQ}
                    onChange={(e) => setSearchQ(e.target.value)}
                    placeholder={t.setup.dlSearchPh}
                    className="rounded-md border border-[#334155] bg-[#0b1120] pl-8 pr-3 py-1 text-xs text-[#f8fafc] w-52 focus:border-[#38bdf8] outline-hidden"
                  />
                </div>
                <button
                  onClick={() => setExpanded(new Set(grouped.map(([c]) => c)))}
                  className="rounded-md border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[11px] text-[#94a3b8] hover:text-[#f8fafc]"
                >
                  {lang === 'en' ? 'Expand All' : 'Tümünü Aç'}
                </button>
                <button
                  onClick={() => setExpanded(new Set())}
                  className="rounded-md border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[11px] text-[#94a3b8] hover:text-[#f8fafc]"
                >
                  {lang === 'en' ? 'Collapse' : 'Daralt'}
                </button>
                <button
                  onClick={selectAllMissing}
                  className="rounded-md border border-[#38bdf8]/50 bg-[#38bdf8]/15 px-2.5 py-1 text-[11px] font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                >
                  {t.setup.dlSelectMissing}
                </button>
                <button
                  onClick={() => setSelected(new Set())}
                  className="rounded-md border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[11px] text-[#cbd5e1] hover:border-[#f59e0b]"
                >
                  {t.setup.dlClearSel}
                </button>
              </div>
            </div>

            {/* Clean Category Chips */}
            <div className="flex flex-wrap items-center gap-1.5 border-t border-[#1e293b] pt-2.5 text-[11px]">
              {([
                ['all', lang === 'en' ? 'All Categories' : 'Tümü'],
                ['map', lang === 'en' ? '🌍 World & Maps' : '🌍 Dünya & Harita'],
                ['ai', lang === 'en' ? '🤖 Offline AI (GGUF)' : '🤖 Yapay Zeka'],
                ['med', lang === 'en' ? '⚕️ Medicine & Flora' : '⚕️ Tıp & Botanik'],
                ['kiwix', lang === 'en' ? '📚 Kiwix & Science' : '📚 Kiwix & Bilim'],
                ['surv', lang === 'en' ? '🔥 Survival & PDFs' : '🔥 Hayatta Kalma & PDF'],
                ['sys', lang === 'en' ? '🔧 Engines & APK' : '🔧 Motor & APK'],
              ] as [CatFilter, string][]).map(([cf, lbl]) => (
                <button
                  key={cf}
                  onClick={() => setCatFilter(cf)}
                  className={`rounded-full border px-3 py-1 font-semibold transition ${
                    catFilter === cf
                      ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]'
                      : 'border-[#1e293b] bg-[#0b1120]/80 text-[#94a3b8] hover:border-[#334155] hover:text-[#e2e8f0]'
                  }`}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          {/* Turkey High-Detail Vector + z17 Satellite + Street Routing Spotlight Card */}
          {(catFilter === 'all' || catFilter === 'map') && trMapItems.length > 0 && (
            <div className="rounded-xl border border-[#10b981]/40 bg-gradient-to-r from-[#0a231c] via-[#111827] to-[#0a231c] p-3.5 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-start gap-3 min-w-0">
                <div className="rounded-lg border border-[#10b981]/40 bg-[#10b981]/15 p-2 shrink-0">
                  <MapPin className="h-5 w-5 text-[#56e5a9]" />
                </div>
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-bold text-[#f8fafc]">
                      {lang === 'en'
                        ? 'Turkey 81-Province Vector, z17 Satellite & Street Routing (~5.3 GB)'
                        : 'Türkiye 81 İl Detaylı Vektör, z17 Uydu & Sokak Rota Haritası (~5.3 GB)'}
                    </span>
                    <span className={`rounded border px-2 py-0.5 font-mono text-[10px] font-bold ${
                      missingTrMapItems.length === 0
                        ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]'
                        : 'border-[#f59e0b]/45 bg-[#f59e0b]/15 text-[#ffc174]'
                    }`}>
                      {missingTrMapItems.length === 0
                        ? (lang === 'en' ? 'ALL TURKEY LAYERS ON DISK ✓' : 'TÜM TÜRKİYE KATMANLARI DİSKTE ✓')
                        : (lang === 'en'
                            ? `${trMapItems.length - missingTrMapItems.length}/${trMapItems.length} on disk`
                            : `${trMapItems.length - missingTrMapItems.length}/${trMapItems.length} diskte`)}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11px] text-[#94a3b8]">
                    {downloadableMissingTrMapItems.length > 0
                      ? (lang === 'en'
                          ? 'Local high-detail Turkey map archives (turkey_vector.pmtiles, turkey_satellite.pmtiles, turkey_routes.bin) were detected and are ready to copy onto this USB.'
                          : 'Bilgisayarınızdaki yüksek detaylı Türkiye harita paketleri (turkey_vector.pmtiles, turkey_satellite.pmtiles, turkey_routes.bin) bulundu ve bu USB belleğe kopyalanmaya hazır.')
                      : missingTrMapItems.length === 0
                        ? (lang === 'en'
                            ? 'Detailed streets/buildings vector, z17 satellite imagery, and turn-by-turn street routing graph are ready on the active disk.'
                            : 'Detaylı sokak/bina vektörü, z17 uydu görüntüsü ve çevrimdışı yol tarifi grafiği seçili USB diskte hazır.')
                        : (lang === 'en'
                            ? 'Place turkey_vector.pmtiles, turkey_satellite.pmtiles and turkey_routes.bin in 02_HARITALAR_VE_POI/Web_Harita/data/ or run the app from the project folder so they can be copied.'
                            : 'Detaylı Türkiye haritası için turkey_vector.pmtiles, turkey_satellite.pmtiles ve turkey_routes.bin dosyalarını 02_HARITALAR_VE_POI/Web_Harita/data/ klasörüne ekleyin veya proje klasöründen başlatın.')}
                  </p>
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-2 shrink-0">
                {downloadableMissingTrMapItems.length > 0 && (
                  <button
                    onClick={() => {
                      const n = new Set(selected);
                      downloadableMissingTrMapItems.forEach((m) => n.add(m.id));
                      setSelected(n);
                      setCatFilter('map');
                    }}
                    className="rounded-md bg-[#10b981] px-3 py-1.5 text-xs font-bold text-[#052e16] hover:bg-[#34d399]"
                  >
                    <Download className="inline h-3.5 w-3.5 mr-1" />
                    {lang === 'en'
                      ? `Select Turkey Maps (${fmtSize(missingTrMapMb)})`
                      : `Türkiye Haritasını Seç (${fmtSize(missingTrMapMb)})`}
                  </button>
                )}
              </div>
            </div>
          )}

          {/* World Map & EMEA Spotlight Card */}
          {(catFilter === 'all' || catFilter === 'map') && worldMapItems.length > 0 && (
            <div className="rounded-xl border border-[#38bdf8]/40 bg-gradient-to-r from-[#0d1930] via-[#111827] to-[#0d1930] p-3.5 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-start gap-3 min-w-0">
                <div className="rounded-lg border border-[#38bdf8]/40 bg-[#38bdf8]/15 p-2 shrink-0">
                  <Globe className="h-5 w-5 text-[#38bdf8]" />
                </div>
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-bold text-[#f8fafc]">
                      {lang === 'en'
                        ? 'Global World Map & EMEA Street Atlas (~40 GB)'
                        : 'Tüm Dünya Haritası & Avrupa/Orta Doğu Sokak Atlası (~40 GB)'}
                    </span>
                    <span className={`rounded border px-2 py-0.5 font-mono text-[10px] font-bold ${
                      missingWorldMapItems.length === 0
                        ? 'border-[#10b981]/50 bg-[#10b981]/15 text-[#56e5a9]'
                        : 'border-[#f59e0b]/45 bg-[#f59e0b]/15 text-[#ffc174]'
                    }`}>
                      {missingWorldMapItems.length === 0
                        ? (lang === 'en' ? 'ALL GLOBAL LAYERS READY ✓' : 'TÜM DÜNYA KATMANLARI KURULU ✓')
                        : (lang === 'en'
                            ? `${worldMapItems.length - missingWorldMapItems.length}/${worldMapItems.length} installed • Missing ${fmtSize(missingWorldMapMb)}`
                            : `${worldMapItems.length - missingWorldMapItems.length}/${worldMapItems.length} kurulu • Eksik ${fmtSize(missingWorldMapMb)}`)}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11px] text-[#94a3b8]">
                    {lang === 'en'
                      ? 'Europe & Middle East street-level (38.5 GB) + Rest of World cities z0-z8 (1.6 GB) + Global GeoNames (130 MB). Target an overflow disk on the right if USB space is limited.'
                      : 'Avrupa & Orta Doğu sokak seviyesi (38.5 GB) + Dünyanın geri kalanı şehir seviyesi z0-z8 (1.6 GB) + GeoNames (130 MB). Disk yeriniz azsa sağdan Ek Arşiv Klasörü seçebilirsiniz.'}
                  </p>
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-2 shrink-0">
                {missingWorldMapItems.length > 0 && (
                  <button
                    onClick={() => {
                      const n = new Set(selected);
                      missingWorldMapItems.forEach((m) => n.add(m.id));
                      setSelected(n);
                      setCatFilter('map');
                    }}
                    className="rounded-md bg-[#f59e0b] px-3 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                  >
                    <Download className="inline h-3.5 w-3.5 mr-1" />
                    {lang === 'en'
                      ? `Select World Maps (${fmtSize(missingWorldMapMb)})`
                      : `Dünya Haritasını Seç (${fmtSize(missingWorldMapMb)})`}
                  </button>
                )}
                <button
                  onClick={() => setCatFilter(catFilter === 'map' ? 'all' : 'map')}
                  className="rounded-md border border-[#38bdf8]/45 bg-[#38bdf8]/15 px-3 py-1.5 text-xs font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                >
                  {catFilter === 'map'
                    ? (lang === 'en' ? 'Show All Categories' : 'Tüm Kategoriler')
                    : (lang === 'en' ? 'Filter Map Packages' : 'Harita Paketlerini Göster')}
                </button>
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12 items-start">
            {kitNotice && (
              <div className="lg:col-span-12 rounded-lg border border-[#f59e0b]/40 bg-[#f59e0b]/10 px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs text-[#fde68a]">
                <span>✅ {kitNotice}</span>
                <button onClick={() => setKitNotice('')} className="text-[#94a3b8] hover:text-white">
                  <X className="h-4 w-4" />
                </button>
              </div>
            )}
            {/* Left Catalog Accordion */}
            <div className="space-y-2.5 lg:col-span-8">
              {grouped.length === 0 && (
                <div className="rounded-xl border border-dashed border-[#334155] bg-[#111827]/70 p-8 text-center text-xs text-[#94a3b8]">
                  {lang === 'en'
                    ? 'No packages match the selected filter.'
                    : 'Seçili filtreye uygun paket bulunamadı.'}
                </div>
              )}
              {grouped.map(([cat, list]) => {
                const open = catFilter !== 'all' || searchQ.trim() !== '' || expanded.has(cat);
                const missingDl = list.filter((i) => !(i.installed_on_target ?? i.installed) && i.downloadable);
                const allSel = missingDl.length > 0 && missingDl.every((i) => selected.has(i.id));
                const instCnt = list.filter((i) => (i.installed_on_target ?? i.installed)).length;
                return (
                  <div key={cat} className="rounded-lg border border-[#334155] bg-[#111827] overflow-hidden">
                    <div
                      onClick={() => {
                        const n = new Set(expanded);
                        if (open) n.delete(cat); else n.add(cat);
                        setExpanded(n);
                      }}
                      className="flex cursor-pointer items-center justify-between bg-[#151d30] px-4 py-2.5"
                    >
                      <div className="flex items-center gap-2 text-xs font-bold text-[#f8fafc]">
                        {missingDl.length > 0 && (
                          <input
                            type="checkbox"
                            checked={allSel}
                            onClick={(e) => e.stopPropagation()}
                            onChange={(e) => {
                              const n = new Set(selected);
                              missingDl.forEach((it) => { if (e.target.checked) n.add(it.id); else n.delete(it.id); });
                              setSelected(n);
                            }}
                            className="accent-[#f59e0b]"
                          />
                        )}
                        {open ? <ChevronDown className="h-4 w-4 text-[#94a3b8]" /> : <ChevronRight className="h-4 w-4 text-[#94a3b8]" />}
                        <span>{localizeCat(cat, lang)}</span>
                      </div>
                      <span className="font-mono text-[11px] text-[#7bd0ff]">
                        {instCnt}/{list.length} • {fmtSize(list.reduce((a, b) => a + b.size_mb, 0))}
                      </span>
                    </div>

                    {open && (
                      <div className="divide-y divide-[#1e293b]">
                        {list.map((it) => {
                          const activeTask = taskById.get(it.id);
                          const isBusy = activeTask && (activeTask.status === 'downloading' || activeTask.status === 'queued' || activeTask.status === 'verifying');
                          return (
                            <div key={it.id} className="flex items-center justify-between gap-2 px-4 py-2.5 hover:bg-[#191f2f]/60">
                              <div className="flex items-start gap-2.5 min-w-0">
                                <input
                                  type="checkbox"
                                  disabled={(it.installed_on_target ?? it.installed) || !it.downloadable}
                                  checked={selected.has(it.id)}
                                  onChange={(e) => {
                                    const n = new Set(selected);
                                    if (e.target.checked) n.add(it.id); else n.delete(it.id);
                                    setSelected(n);
                                  }}
                                  className="mt-1 accent-[#f59e0b] disabled:opacity-25"
                                />
                                <div className="min-w-0">
                                  <div className="flex flex-wrap items-center gap-1.5">
                                    <span className="truncate text-xs font-semibold text-[#f8fafc]">{it.name}</span>
                                    <span className="rounded bg-[#0b1120] border border-[#1e293b] px-1.5 py-0.5 font-mono text-[9px] text-[#94a3b8]">
                                      {it.source_label}
                                    </span>
                                    {it.source_label.includes('HAI-DEF') && (
                                      <span className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#ffc174]">
                                        ⚕️ {lang === 'en' ? 'HAI-DEF Non-Diagnostic' : 'HAI-DEF · Tıbbi Tanı Değil'}
                                      </span>
                                    )}
                                  </div>
                                   <div className="text-[11px] text-[#94a3b8] line-clamp-1">{it.description}</div>
                                   <div className="mt-0.5 truncate font-mono text-[10px] text-[#64748b]" title={joinTargetPath(dlTargetRoot || snap.usb_root, it.rel_path)}>
                                     {shortRelHint(it.rel_path)}
                                   </div>
                                 </div>
                               </div>

                               <div className="flex items-center gap-2 shrink-0 font-mono text-[11px]">
                                 <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 text-[10px] text-[#7bd0ff]">
                                   {it.lang.toUpperCase()}
                                 </span>
                                 <span className="w-16 text-right text-[#cbd5e1]">{fmtSize(it.size_mb)}</span>
                                 {(it.installed_on_target ?? it.installed) ? (
                                   <div className="flex items-center gap-1">
                                     <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2 py-0.5 text-[10px] text-[#56e5a9]">
                                       <Check className="inline h-3 w-3 mr-0.5" />{t.setup.dlInstalledBadge}
                                     </span>
                                     <button
                                       onClick={() => revealInFolder(it.rel_path)}
                                       title={lang === 'en' ? 'Open folder on disk' : 'Diskteki klasörü aç'}
                                       className="rounded border border-[#334155] bg-[#0b1120] p-1 text-[#7bd0ff] hover:border-[#38bdf8]"
                                     >
                                       <FolderOpen className="h-3 w-3" />
                                     </button>
                                   </div>
                                 ) : it.installed ? (
                                   <div className="flex items-center gap-1">
                                     <span className="rounded border border-[#38bdf8]/40 bg-[#0ea5e9]/15 px-2 py-0.5 text-[10px] text-[#7bd0ff]" title={lang === 'en' ? 'Present in overflow folder; click Download to copy/install onto active target USB' : 'Ek arşiv klasöründe mevcut; bu USB belleğe kurmak için İndire basabilirsiniz'}>
                                       {lang === 'en' ? 'In Extra Root' : 'Ek Arşivde'}
                                     </span>
                                     {it.downloadable && (
                                       <button onClick={() => startSingleDownload(it.id)} className="rounded border border-[#f59e0b]/40 px-2 py-0.5 text-[10px] font-semibold text-[#f59e0b]">
                                         {lang === 'en' ? 'Install to Disk' : 'Diske Kur'}
                                       </button>
                                     )}
                                   </div>
                                 ) : !it.downloadable ? (
                                  <span className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#64748b]">
                                    {t.setup.dlUsbOnlyBadge}
                                  </span>
                                ) : isBusy ? (
                                  <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2 py-0.5 text-[10px] text-[#7bd0ff]">
                                    {activeTask.status === 'queued' ? t.setup.queueQueued : `${activeTask.speed_mbps} MB/s`}
                                  </span>
                                ) : (
                                  <button
                                    onClick={() => startSingleDownload(it.id)}
                                    className="rounded border border-[#f59e0b]/60 bg-[#f59e0b]/15 px-2.5 py-0.5 text-[10px] font-bold text-[#ffc174] hover:bg-[#f59e0b] hover:text-[#0b1120]"
                                  >
                                    <Download className="inline h-3 w-3 mr-0.5" />{t.setup.dlDirectBtn}
                                  </button>
                                )}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            {/* Sticky Right Review & Queue Panel */}
            <div className="space-y-4 lg:col-span-4 lg:sticky lg:top-2 lg:self-start lg:max-h-[calc(100vh-5.5rem)] lg:overflow-y-auto pr-0.5">
              {/* Review Card */}
              <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
                <div className="flex items-center justify-between">
                  <div className="font-bold text-sm text-[#f8fafc]">{t.setup.dlReviewTitle}</div>
                  <span className="font-mono text-sm font-bold text-[#f59e0b]">{fmtSize(missingSizeMb)}</span>
                </div>
                <div className="text-xs text-[#94a3b8]">
                  {t.setup.dlSelectedCount}: <b className="text-[#7bd0ff]">{selectedItemsList.length}</b> •{' '}
                  {t.setup.dlDiskFree}: <b className="text-[#56e5a9]">
                    {(() => {
                      const eff = dlTargetRoot.trim() || snap.usb_root;
                      const dr = drives.find((d) => eff === d.path || eff.startsWith(`${d.path}/`) || eff.startsWith(`${d.path}\\`));
                      const fg = eff === snap.usb_root ? snap.disk_free_gb : (dr?.free_gb ?? snap.disk_free_gb);
                      return `${fg} GiB`;
                    })()}
                  </b>
                </div>

                {/* Active background queue summary when checkboxes are empty */}
                {selectedItemsList.length === 0 && (() => {
                  const activeList = tasks.filter((tk) => tk.status === 'downloading' || tk.status === 'verifying' || tk.status === 'queued');
                  if (!activeList.length) return null;
                  const sumSpd = activeList.reduce((s, tk) => s + (tk.speed_mbps || 0), 0);
                  const sumDl = activeList.reduce((s, tk) => s + (tk.downloaded_bytes || 0), 0);
                  const sumTot = activeList.reduce((s, tk) => s + (tk.total_bytes || 0), 0);
                  const pctAll = sumTot > 0 ? Math.min(100, Math.round((sumDl / sumTot) * 100)) : 0;
                  return (
                    <div className="rounded-lg border border-[#38bdf8]/45 bg-[#38bdf8]/10 px-3 py-2 text-[11px] font-mono text-[#7bd0ff] space-y-1">
                      <div className="flex items-center justify-between font-bold">
                        <span>⚡ {lang === 'en' ? `Active Queue: ${activeList.length} files` : `İndirme Sürüyor: ${activeList.length} dosya`}</span>
                        <span className="text-[#56e5a9]">{pctAll}% • {sumSpd.toFixed(1)} MB/s</span>
                      </div>
                      <div className="h-1.5 w-full rounded bg-[#0b1120] overflow-hidden">
                        <div className="h-full bg-[#10b981] transition-all" style={{ width: `${pctAll}%` }} />
                      </div>
                    </div>
                  );
                })()}

                {/* Primary Download CTA always visible near top without scrolling */}
                <button
                  disabled={selectedItemsList.length === 0 || dlStarting}
                  onClick={startSelectedDownloads}
                  className="w-full rounded bg-[#f59e0b] py-2.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-40 shadow-lg"
                >
                  <Download className="inline h-4 w-4 mr-1.5" />
                  {dlStarting ? (lang === 'en' ? 'Starting...' : 'Başlatılıyor...') : `${t.setup.dlStartBtn} (${selectedItemsList.length})`}
                </button>

                {/* Promote Overflow Folder -> Main Active USB CTA */}
                {dlTargetRoot.trim() && dlTargetRoot.trim().replace(/[\\/]+$/, '') !== snap.usb_root.replace(/[\\/]+$/, '') && (
                  <div className="rounded-lg border border-[#f59e0b]/55 bg-[#f59e0b]/12 p-2.5 space-y-2 text-[11px]">
                    <div className="text-[#fde68a] leading-snug">
                      {lang === 'en'
                        ? `Notice: "${dlTargetRoot}" is currently only an Extra Folder — the catalog still counts installs on "${snap.usb_root}".`
                        : `Dikkat: "${dlTargetRoot}" şu an Ek Arşiv olarak seçili — katalog hâlâ "${snap.usb_root}" diskindeki kurulumu gösteriyor!`}
                    </div>
                    <button
                      type="button"
                      onClick={() => applyUsbPath(dlTargetRoot.trim(), true)}
                      className="w-full rounded bg-[#10b981] py-1.5 text-[11px] font-bold text-[#0b1120] hover:bg-[#34d399]"
                    >
                      🔄 {lang === 'en' ? 'Set This Drive as Main Disk & Start Fresh' : 'Bu Diski Ana Kurulum Diski Yap & Sıfırdan Başlat'}
                    </button>
                  </div>
                )}

                {/* Target Disk / Overflow Folder Selector */}
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1.5 text-[11px]">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-semibold text-[#cbd5e1]">
                      {lang === 'en' ? 'Download Destination Folder' : 'İndirilecek Disk / Klasör'}
                    </span>
                    <button
                      onClick={browseDownloadTarget}
                      disabled={dlBrowseBusy}
                      className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2 py-0.5 font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25 disabled:opacity-40"
                    >
                      <FolderOpen className="inline h-3 w-3 mr-1" />
                      {lang === 'en' ? 'Choose Folder' : 'Farklı Klasör Seç'}
                    </button>
                  </div>
                  <select
                    value={dlTargetRoot || snap.usb_root}
                    onChange={(e) => setDlTargetRoot(e.target.value)}
                    className="w-full rounded border border-[#334155] bg-[#111827] px-2 py-1.5 font-mono text-[11px] text-[#7bd0ff]"
                  >
                    <option value={snap.usb_root}>
                      {`${snap.usb_root} (${lang === 'en' ? 'Main Disk' : 'Ana Disk'} • ${snap.disk_free_gb} GB)`}
                    </option>
                    {(snap.extra_archive_roots || [])
                      .filter((r) => r !== snap.usb_root)
                      .map((r) => (
                        <option key={`ex-${r}`} value={r}>
                          {`${r} (${lang === 'en' ? 'Overflow Archive' : 'Ek Arşiv Klasörü'})`}
                        </option>
                      ))}
                    {dlTargetRoot &&
                      dlTargetRoot !== snap.usb_root &&
                      !(snap.extra_archive_roots || []).includes(dlTargetRoot) && (
                        <option value={dlTargetRoot}>{dlTargetRoot}</option>
                      )}
                    {drives
                      .filter((d) => d.path !== snap.usb_root && !(snap.extra_archive_roots || []).includes(d.path) && d.path !== dlTargetRoot)
                      .map((d) => (
                        <option key={`dr-${d.path}`} value={d.path}>
                          {`${d.path} (${d.label} • ${d.free_gb}/${d.total_gb} GB ${lang === 'en' ? 'free' : 'boş'})`}
                        </option>
                      ))}
                  </select>
                </div>

                {selectedItemsList.length > 0 ? (
                  <div className="max-h-36 overflow-y-auto rounded border border-[#1e293b] bg-[#0b1120] p-2 space-y-1">
                    {selectedItemsList.map((si) => (
                      <div key={si.id} className="flex items-center justify-between text-[11px] text-[#e2e8f0]">
                        <span className="truncate pr-2">• {si.name}</span>
                        <div className="flex items-center gap-1.5 shrink-0 font-mono text-[10px] text-[#94a3b8]">
                          <span>{fmtSize(si.size_mb)}</span>
                          <button
                            onClick={() => {
                              const n = new Set(selected);
                              n.delete(si.id);
                              setSelected(n);
                            }}
                            className="text-[#94a3b8] hover:text-[#ffb4ab]"
                          >
                            <X className="h-3 w-3" />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="rounded border border-dashed border-[#334155] bg-[#0b1120] p-2.5 text-[11px] text-[#94a3b8]">
                    {t.setup.dlEmptySel}
                  </div>
                )}

                {/* İndirme Yöntemi: Doğrudan HTTP / Torrent (P2P) */}
                <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1.5 text-[11px]">
                  <div className="font-semibold text-[#cbd5e1]">
                    {lang === 'en' ? 'Download Method' : 'İndirme Yöntemi'}
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    <button
                      type="button"
                      onClick={() => setDlMethod('direct')}
                      className={`rounded border px-2 py-1.5 text-[11px] font-bold ${
                        dlMethod === 'direct'
                          ? 'border-[#10b981]/60 bg-[#10b981]/15 text-[#56e5a9]'
                          : 'border-[#334155] bg-[#111827] text-[#94a3b8]'
                      }`}
                    >
                      ⚡ {lang === 'en' ? 'Direct HTTP' : 'Doğrudan HTTP'}
                    </button>
                    <button
                      type="button"
                      onClick={() => setDlMethod('torrent')}
                      className={`rounded border px-2 py-1.5 text-[11px] font-bold ${
                        dlMethod === 'torrent'
                          ? 'border-[#38bdf8]/60 bg-[#38bdf8]/15 text-[#7bd0ff]'
                          : 'border-[#334155] bg-[#111827] text-[#94a3b8]'
                      }`}
                    >
                      🧲 {lang === 'en' ? 'Torrent (P2P)' : 'Torrent (P2P)'}
                    </button>
                  </div>
                  <p className="text-[10px] text-[#94a3b8] leading-relaxed">
                    {dlMethod === 'torrent'
                      ? (lang === 'en'
                          ? 'Built-in pure-Rust BitTorrent (BEP-3/BEP-15) + Multi-Mirror WebSeed engine with piece-level SHA-1 verification and resume. Zero external software needed!'
                          : 'Dahili Saf Rust BitTorrent + Çoklu Ayna WebSeed motoru: her 4 MB parça SHA-1 ile doğrulanır, kesintiden kaldığı yerden devam eder. Harici program gerekmez!')
                      : (lang === 'en'
                          ? 'Multi-mirror HTTP range download with resume retries and SHA-256 verification. Works cleanly across Kiwix mirrors.'
                          : 'Çoklu Kiwix aynası üzerinden kesintiden otomatik devam eden, yeniden denemeli ve SHA-256 doğrulamalı hızlı HTTP indirme.')}
                  </p>
                </div>

                {/* Feature #2: Smart Space-Aware Planner & Portable .torrent Export */}
                <div id="smart-planner-box" className="rounded border border-[#38bdf8]/30 bg-[#080d1a] p-2.5 space-y-2 text-[11px]">
                  {savedQueuePlan && (savedQueuePlan.immediate_ids?.length > 0 || savedQueuePlan.deferred_ids?.length > 0) && (() => {
                    const remainingSaved = [...(savedQueuePlan.immediate_ids || []), ...(savedQueuePlan.deferred_ids || [])].filter((id) => {
                      const item = catalog.find((c) => c.id === id);
                      return item && item.downloadable && !(item.installed_on_target ?? item.installed);
                    });
                    if (!remainingSaved.length) return null;
                    return (
                      <div className="rounded border border-[#10b981]/40 bg-[#10b981]/10 p-2 space-y-1.5">
                        <div className="flex items-center justify-between text-[10px] font-bold text-[#56e5a9]">
                          <span>
                            {lang === 'en'
                              ? `Saved Queue Ready (${remainingSaved.length} remaining)`
                              : `Kaydedilmiş İndirme Kuyruğu (${remainingSaved.length} dosya kaldı)`}
                          </span>
                          {savedQueuePlan.night_mode && <span>🌙 {lang === 'en' ? 'Night Mode' : 'Gece Modu'}</span>}
                        </div>
                        <button
                          type="button"
                          onClick={async () => {
                            const eff = dlTargetRoot.trim() || snap.usb_root;
                            setDlStarting(true);
                            await fetch('/api/downloads/start', {
                              method: 'POST',
                              headers: { 'Content-Type': 'application/json' },
                              body: JSON.stringify({ ids: remainingSaved, target_root: eff !== snap.usb_root ? eff : undefined, download_method: dlMethod, force_target: true }),
                            });
                            loadDownloads();
                          }}
                          className="w-full rounded bg-[#10b981] py-1 font-bold text-[#0b1120] hover:bg-[#34d399]"
                        >
                          ▶ {lang === 'en' ? `Resume Remaining (${remainingSaved.length})` : `Kaldığı Yerden Sürdür (${remainingSaved.length})`}
                        </button>
                      </div>
                    );
                  })()}
                  <div className="flex items-center justify-between">
                    <span className="font-bold text-[#7bd0ff]">
                      {lang === 'en' ? 'Smart Space Planner & Torrent Export' : 'Akıllı İndirme Planlayıcı & .torrent Dışa Aktarma'}
                    </span>
                    <label className="flex items-center gap-1 text-[10px] text-[#cbd5e1] cursor-pointer">
                      <input type="checkbox" checked={nightMode} onChange={(e) => setNightMode(e.target.checked)} className="accent-[#38bdf8]" />
                      {lang === 'en' ? 'Night Resume' : 'Gece/Devam Modu'}
                    </label>
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    <button
                      type="button"
                      disabled={planBusy}
                      onClick={() => runSmartPlanner(false)}
                      className="rounded border border-[#38bdf8]/40 bg-[#0284c7]/15 py-1.5 font-bold text-[#7bd0ff] hover:bg-[#0284c7]/25"
                    >
                      ⚡ {lang === 'en' ? 'Analyze Fit Order' : 'Sığan Önceliği Hesapla'}
                    </button>
                    <button
                      type="button"
                      onClick={exportPortableTorrents}
                      className="rounded border border-[#10b981]/40 bg-[#10b981]/15 py-1.5 font-bold text-[#56e5a9] hover:bg-[#10b981]/25"
                    >
                      🧲 {lang === 'en' ? 'Export .torrent List' : 'Başka PC İçin .torrent'}
                    </button>
                  </div>
                  {smartPlan && (
                    <div className="rounded border border-[#1e293b] bg-[#0b1120] p-2 space-y-1 font-mono text-[10px]">
                      <div className="text-[#56e5a9]">
                        ✓ {lang === 'en' ? 'Fits Survival-First:' : 'Öncelikli Sığan:'} <b>{smartPlan.immediate_ids.length}</b> ({fmtSize(smartPlan.immediate_mb)})
                      </div>
                      <div className="text-[#ffc174]">
                        ⏳ {lang === 'en' ? 'Deferred / Excess:' : 'Kuyruğa Ertelenen:'} <b>{smartPlan.deferred_ids.length}</b> ({fmtSize(smartPlan.deferred_mb)})
                      </div>
                      {smartPlan.immediate_ids.length > 0 && (
                        <button
                          type="button"
                          onClick={() => runSmartPlanner(true)}
                          className="mt-1 w-full rounded bg-[#38bdf8] py-1 font-sans text-[11px] font-bold text-[#0b1120]"
                        >
                          {lang === 'en' ? `Start Fitting Priority Pack (${smartPlan.immediate_ids.length})` : `Önce Sığan Sağkalım Paketini Kur (${smartPlan.immediate_ids.length})`}
                        </button>
                      )}
                    </div>
                  )}
                  {torExportMsg && <div className="text-[10px] text-[#56e5a9]">{torExportMsg}</div>}
                </div>
              </div>

              {/* Live Queue */}
              <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <div className="font-bold text-xs uppercase tracking-wider text-[#94a3b8]">{t.setup.queueTitle}</div>
                    {(() => {
                      const totSpeed = tasks.filter((x) => x.status === 'downloading').reduce((s, x) => s + (x.speed_mbps || 0), 0);
                      return totSpeed > 0.01 ? (
                        <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-1.5 py-0.5 font-mono text-[10px] font-bold text-[#56e5a9]">
                          ⚡ {totSpeed.toFixed(1)} MB/s
                        </span>
                      ) : null;
                    })()}
                  </div>
                  <div className="flex gap-1.5">
                    {tasks.some((tk) => tk.status === 'error' || tk.status === 'paused') && (
                      <button
                        onClick={retryAllErrors}
                        className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2 py-0.5 text-[10px] font-semibold text-[#ffc174]"
                      >
                        <RotateCcw className="inline h-2.5 w-2.5 mr-0.5" />{t.setup.queueRetryErr}
                      </button>
                    )}
                    {tasks.length > 0 && (
                      <button
                        onClick={clearFinishedQueue}
                        className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#94a3b8] hover:text-[#f8fafc]"
                      >
                        <Trash2 className="inline h-2.5 w-2.5 mr-0.5" />{t.setup.queueClearDone}
                      </button>
                    )}
                  </div>
                </div>

                <div className="space-y-2 max-h-96 overflow-y-auto">
                  {tasks.length === 0 && <div className="text-xs text-[#64748b] py-3">{t.setup.queueEmpty}</div>}
                  {sortedTasks.map((tk) => {
                    const pct = tk.total_bytes > 0 ? Math.min(100, Math.round((tk.downloaded_bytes / tk.total_bytes) * 100)) : 0;
                    return (
                      <div key={tk.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1.5">
                        <div className="flex items-center justify-between gap-2 text-xs">
                          <span className="truncate font-semibold text-[#f8fafc]">{tk.name}</span>
                          <span className={`font-mono text-[10px] shrink-0 ${
                            tk.status === 'done'
                              ? 'text-[#56e5a9]'
                              : tk.status === 'error'
                                ? 'text-[#ffb4ab]'
                                : 'text-[#7bd0ff]'
                          }`}>
                            {tk.status === 'done' ? t.setup.queueDone
                              : tk.status === 'queued' ? t.setup.queueQueued
                                : tk.status === 'paused' ? t.setup.queuePaused
                                  : tk.status === 'error' ? t.setup.queueError
                                    : `${pct}% • ${tk.speed_mbps} MB/s`}
                          </span>
                        </div>

                        <div className="h-1.5 rounded bg-[#151d30] overflow-hidden">
                          <div
                            className={`h-full transition-all ${
                              tk.status === 'error' ? 'bg-[#ef4444]' : tk.status === 'done' ? 'bg-[#10b981]' : 'bg-[#f59e0b]'
                            }`}
                            style={{ width: `${tk.status === 'done' ? 100 : pct}%` }}
                          />
                        </div>

                        <div className="flex items-center justify-between gap-2 text-[10px] font-mono text-[#94a3b8]">
                          <span>{fmtBytes(tk.downloaded_bytes)} / {fmtBytes(tk.total_bytes)}</span>
                          <div className="flex items-center gap-1.5">
                            {(tk.status === 'downloading' || tk.status === 'queued') && (
                              <button onClick={() => pauseTask(tk.id)} className="rounded border border-[#334155] px-1.5 py-0.5 hover:text-[#f59e0b]">
                                <Pause className="inline h-2.5 w-2.5" />
                              </button>
                            )}
                            {(tk.status === 'error' || tk.status === 'paused') && (
                              <button onClick={() => retryTask(tk.id)} className="rounded border border-[#f59e0b]/40 px-1.5 py-0.5 text-[#ffc174]">
                                <RotateCcw className="inline h-2.5 w-2.5" />
                              </button>
                            )}
                            <button onClick={() => cancelTask(tk.id)} className="rounded border border-[#334155] px-1.5 py-0.5 hover:text-[#ffb4ab]">
                              <X className="inline h-2.5 w-2.5" />
                            </button>
                          </div>
                        </div>

                        {tk.mirror_note && tk.status === 'downloading' && (
                          <div className="font-mono text-[9.5px] text-[#38bdf8] truncate">
                            {tk.mirror_note}
                          </div>
                        )}
                        {tk.sha256 && (
                          <div className="font-mono text-[10px] text-[#56e5a9] truncate">
                            <CheckCircle2 className="inline h-3 w-3 mr-1" />sha256: {tk.sha256.slice(0, 24)}...
                          </div>
                        )}
                        <div className="flex items-center justify-between gap-2 pt-0.5">
                          <span className="truncate font-mono text-[10px] text-[#7bd0ff]" title={joinTargetPath(snap.usb_root, tk.rel_path)}>
                            📁 {joinTargetPath(snap.usb_root, tk.rel_path)}
                          </span>
                          {tk.status === 'done' && (
                            <button
                              onClick={() => revealInFolder(tk.rel_path)}
                              title={lang === 'en' ? 'Open folder on disk' : 'Klasörde Göster'}
                              className="shrink-0 rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#7bd0ff] hover:bg-[#38bdf8] hover:text-[#0b1120]"
                            >
                              <FolderOpen className="inline h-2.5 w-2.5 mr-0.5" />{lang === 'en' ? 'Folder' : 'Klasör'}
                            </button>
                          )}
                        </div>
                        {tk.error && (
                          <div className="text-[10px] text-[#ffb4ab] break-words">
                            <AlertTriangle className="inline h-3 w-3 mr-1" />{tk.error}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 4: Live Kiwix OPDS Universe (2,500+ official ZIM packages — TED, StackExchange, DevDocs, LibreTexts, Gutenberg...) */}
      {tab === 'remote' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          <div className="space-y-3 lg:col-span-8">
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 className="text-sm font-bold text-[#f8fafc] flex items-center gap-1.5">
                    <Globe className="h-4 w-4 text-[#38bdf8]" />
                    <span>{lang === 'en' ? 'Kiwix Official Live Library (2,500+ ZIMs)' : 'Resmi Kiwix Canlı Kütüphanesi (2.500+ ZIM Paketi)'}</span>
                  </h3>
                  <p className="text-[11px] text-[#94a3b8]">
                    {lang === 'en'
                      ? 'Search live library.kiwix.org archives (TED, StackExchange, PhET, Gutenberg, Wikivoyage, DevDocs) and download at full 6-stream speed directly to your disk.'
                      : 'library.kiwix.org canlı arşivinden (TED, StackExchange, DevDocs, LibreTexts, Gutenberg, Wikivoyage, Türkçe paketler) dilediğinizi arayıp 6 kanallı hızla diskinize indirin.'}
                  </p>
                </div>
                {remTotal > 0 && (
                  <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 font-mono text-[11px] text-[#7bd0ff]">
                    {remTotal.toLocaleString(lang === 'en' ? 'en-US' : 'tr-TR')} {lang === 'en' ? 'ZIMs found' : 'ZIM bulundu'}
                  </span>
                )}
              </div>

              {/* Search controls */}
              <div className="flex flex-wrap gap-2">
                <div className="relative flex-1 min-w-[180px]">
                  <input
                    value={remQ}
                    onChange={(e) => setRemQ(e.target.value)}
                    onKeyDown={(e) => e.key === 'Enter' && searchRemoteKiwix({ start: 0 })}
                    placeholder={lang === 'en' ? 'Search TED, survivor, python, medical, linux, turk...' : 'Ara: survivor, ted, medical, python, linux, nasa, survival...'}
                    className="w-full rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 pr-7 text-xs text-[#f8fafc]"
                  />
                  {remQ && (
                    <button
                      onClick={() => searchRemoteKiwix({ q: '', start: 0 })}
                      className="absolute right-2 top-1.5 text-[#94a3b8] hover:text-[#f8fafc]"
                      title={lang === 'en' ? 'Clear search' : 'Aramayı temizle'}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
                <select
                  value={remCat}
                  onChange={(e) => searchRemoteKiwix({ cat: e.target.value, start: 0 })}
                  className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#7bd0ff]"
                >
                  <option value="">{lang === 'en' ? 'All Categories (2,500+)' : 'Tüm Kategoriler (2.500+)'}</option>
                  <option value="ted">{lang === 'en' ? 'TED Talks (359+)' : 'TED Konferansları (359+)'}</option>
                  <option value="stack_exchange">Stack Exchange (362+)</option>
                  <option value="wikipedia">{lang === 'en' ? 'Wikipedia (All Languages)' : 'Wikipedia (Tüm Diller)'}</option>
                  <option value="phet">{lang === 'en' ? 'PhET Science Simulations' : 'PhET Bilim Simülasyonları'}</option>
                  <option value="books">{lang === 'en' ? 'Books' : 'Kitaplar (Books)'}</option>
                  <option value="gutenberg">Project Gutenberg</option>
                  <option value="education">{lang === 'en' ? 'Education / LibreTexts' : 'Eğitim / LibreTexts'}</option>
                  <option value="mooc">{lang === 'en' ? 'MOOC Open Courses' : 'MOOC Açık Dersler'}</option>
                  <option value="iFixit">{lang === 'en' ? 'iFixit Repair Manuals' : 'iFixit Tamir Rehberleri'}</option>
                  <option value="wikivoyage">{lang === 'en' ? 'Wikivoyage Travel Guides' : 'Wikivoyage Seyahat & Harita'}</option>
                  <option value="wikiversity">Wikiversity</option>
                  <option value="wikibooks">Wikibooks</option>
                  <option value="wikisource">Wikisource</option>
                  <option value="wikiquote">Wikiquote</option>
                  <option value="wiktionary">Wiktionary</option>
                  <option value="vikidia">Vikidia</option>
                  <option value="usaiddec">USAID DEC</option>
                  <option value="psiram">Psiram</option>
                  <option value="other">{lang === 'en' ? 'Other (Survivor, Linux, NASA, DevDocs, Med)' : 'Diğer (Survivor, Linux, NASA, DevDocs, Tıp)'}</option>
                </select>
                <select
                  value={remLang}
                  onChange={(e) => searchRemoteKiwix({ lang: e.target.value, start: 0 })}
                  className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-xs text-[#cbd5e1]"
                >
                  <option value="">{lang === 'en' ? 'All Languages' : 'Tüm Diller'}</option>
                  <option value="tur">{lang === 'en' ? 'Turkish (tur)' : 'Türkçe / TR Altyazılı (tur)'}</option>
                  <option value="eng">{lang === 'en' ? 'English (eng)' : 'İngilizce (eng)'}</option>
                </select>
                <select
                  value={remPerPage}
                  onChange={(e) => searchRemoteKiwix({ count: Number(e.target.value), start: 0 })}
                  className="rounded border border-[#334155] bg-[#0b1120] px-2 py-1.5 font-mono text-xs text-[#cbd5e1]"
                  title={lang === 'en' ? 'ZIMs per page' : 'Sayfa başına ZIM'}
                >
                  <option value={50}>50 / {lang === 'en' ? 'page' : 'sayfa'}</option>
                  <option value={100}>100 / {lang === 'en' ? 'page' : 'sayfa'}</option>
                  <option value={200}>200 / {lang === 'en' ? 'page' : 'sayfa'}</option>
                </select>
                <button
                  onClick={() => searchRemoteKiwix({ start: 0 })}
                  disabled={remLoading}
                  className="rounded bg-[#f59e0b] px-4 py-1.5 text-xs font-bold text-[#0b1120] hover:bg-[#fbbf24] disabled:opacity-50"
                >
                  <Search className="inline h-3.5 w-3.5 mr-1" />
                  {remLoading ? (lang === 'en' ? 'Searching...' : 'Aranıyor...') : (lang === 'en' ? 'Search' : 'Ara')}
                </button>
              </div>

              {/* Quick Topic Pills */}
              <div className="flex flex-wrap gap-1.5 text-[11px]">
                {[
                  [lang === 'en' ? 'All (2,500+)' : 'Tümü (2.500+)', { q: '', cat: '', lang: '', start: 0 }],
                  [lang === 'en' ? 'All TED (359)' : 'TED Tümü (359)', { q: '', cat: 'ted', lang: '', start: 0 }],
                  [lang === 'en' ? 'TED (TR Subtitled)' : 'TED (TR Altyazılı)', { q: '', cat: 'ted', lang: 'tur', start: 0 }],
                  [lang === 'en' ? 'All Turkish (382)' : 'Türkçe Tümü (382)', { q: '', cat: '', lang: 'tur', start: 0 }],
                  [lang === 'en' ? 'Survivor / Survival' : 'Survivor / Hayatta Kalma', { q: 'survivor', cat: '', lang: '', start: 0 }],
                  [lang === 'en' ? 'Stack Exchange Tech' : 'Stack Exchange Teknik', { q: '', cat: 'stack_exchange', lang: 'eng', start: 0 }],
                  [lang === 'en' ? 'DevDocs Programming' : 'DevDocs Programlama', { q: 'devdocs', cat: '', lang: '', start: 0 }],
                  [lang === 'en' ? 'Gutenberg Books' : 'Gutenberg Kitaplar', { q: '', cat: 'gutenberg', lang: 'eng', start: 0 }],
                  [lang === 'en' ? 'PhET Simulations' : 'PhET Simülasyon', { q: '', cat: 'phet', lang: '', start: 0 }],
                ].map(([lbl, cfg]) => (
                  <button
                    key={String(lbl)}
                    onClick={() => searchRemoteKiwix(cfg as any)}
                    className="rounded-full border border-[#334155] bg-[#0b1120] px-2.5 py-1 text-[#cbd5e1] hover:border-[#f59e0b] hover:text-[#ffc174]"
                  >
                    {String(lbl)}
                  </button>
                ))}
              </div>
            </div>

            {remErr && (
              <div className="rounded border border-[#ffdad6]/40 bg-[#93000a]/40 p-3 text-xs text-[#ffb4ab]">
                <AlertTriangle className="inline h-3.5 w-3.5 mr-1" />{remErr}
              </div>
            )}

            {/* Pagination Summary + Controls (Top) */}
            {renderRemotePagination(true)}

            <div className="rounded-lg border border-[#334155] bg-[#111827] divide-y divide-[#1e293b]">
              {remEntries.length === 0 && !remLoading && (
                <div className="p-6 text-center text-xs text-[#94a3b8]">
                  {lang === 'en'
                    ? 'Select a topic above or enter a keyword and click "Search".'
                    : 'Yukarıdan bir konu seçin veya anahtar kelime yazıp "Ara" butonuna basın.'}
                </div>
              )}
              {remEntries.map((ent) => {
                const tk = taskById.get(ent.id);
                const busy = tk && (tk.status === 'downloading' || tk.status === 'queued' || tk.status === 'verifying');
                return (
                  <div key={ent.id} className="flex flex-wrap items-center justify-between gap-3 p-3.5 hover:bg-[#191f2f]/60">
                    <div className="min-w-0 flex-1 space-y-0.5">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-bold text-[#f8fafc]">{ent.title}</span>
                        {ent.category && (
                          <span className="rounded border border-[#334155] bg-[#0b1120] px-1.5 py-0.5 font-mono text-[9px] text-[#38bdf8]">
                            {ent.category}
                          </span>
                        )}
                        <span className="rounded bg-[#0b1120] px-1.5 py-0.5 font-mono text-[9px] text-[#94a3b8]">
                          {ent.language.toUpperCase()}
                        </span>
                        {ent.flavour && (
                          <span className="rounded bg-[#0b1120] px-1.5 py-0.5 font-mono text-[9px] text-[#ffc174]">
                            {ent.flavour}
                          </span>
                        )}
                      </div>
                      <div className="text-[11px] text-[#94a3b8] line-clamp-1">{ent.summary || ent.filename}</div>
                      <div className="flex flex-wrap items-center gap-3 font-mono text-[10px] text-[#64748b]">
                        <span>{ent.article_count.toLocaleString('tr-TR')} madde</span>
                        {ent.media_count > 0 && <span>{ent.media_count.toLocaleString('tr-TR')} medya/video</span>}
                        <span className="truncate">📁 {joinTargetPath(snap.usb_root, ent.rel_path)}</span>
                      </div>
                    </div>

                    <div className="flex items-center gap-2 shrink-0 font-mono text-[11px]">
                      <span className="text-[#cbd5e1] font-bold">{fmtSize(ent.size_mb)}</span>
                      {ent.installed || tk?.status === 'done' ? (
                        <button
                          onClick={() => revealInFolder(ent.rel_path)}
                          className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-2.5 py-1 text-[10px] text-[#56e5a9]"
                        >
                          <Check className="inline h-3 w-3 mr-0.5" />{lang === 'en' ? 'READY ✓' : 'HAZIR ✓'}
                        </button>
                      ) : busy ? (
                        <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-1 text-[10px] text-[#7bd0ff]">
                          {tk.status === 'queued' ? t.setup.queueQueued : `${tk.speed_mbps} MB/s`}
                        </span>
                      ) : (
                        <button
                          onClick={() => startRemoteDownload(ent)}
                          className="rounded border border-[#f59e0b]/60 bg-[#f59e0b] px-3 py-1 text-[11px] font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                        >
                          <Download className="inline h-3.5 w-3.5 mr-1" />{t.setup.dlDirectBtn}
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
            {renderRemotePagination(false)}
          </div>

          {/* Side Live Queue on Tab 4 as well */}
          <div className="space-y-4 lg:col-span-4">
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <div className="font-bold text-xs uppercase tracking-wider text-[#94a3b8]">{t.setup.queueTitle}</div>
                  {(() => {
                    const totSpeed = tasks.filter((x) => x.status === 'downloading').reduce((s, x) => s + (x.speed_mbps || 0), 0);
                    return totSpeed > 0.01 ? (
                      <span className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-1.5 py-0.5 font-mono text-[10px] font-bold text-[#56e5a9]">
                        ⚡ {totSpeed.toFixed(1)} MB/s
                      </span>
                    ) : null;
                  })()}
                </div>
                {tasks.length > 0 && (
                  <button
                    onClick={clearFinishedQueue}
                    className="rounded border border-[#334155] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#94a3b8] hover:text-[#f8fafc]"
                  >
                    <Trash2 className="inline h-2.5 w-2.5 mr-0.5" />{t.setup.queueClearDone}
                  </button>
                )}
              </div>
              <div className="space-y-2 max-h-[540px] overflow-y-auto">
                {tasks.length === 0 && <div className="text-xs text-[#64748b] py-3">{t.setup.queueEmpty}</div>}
                {sortedTasks.map((tk) => {
                  const pct = tk.total_bytes > 0 ? Math.min(100, Math.round((tk.downloaded_bytes / tk.total_bytes) * 100)) : 0;
                  return (
                    <div key={tk.id} className="rounded border border-[#1e293b] bg-[#0b1120] p-2.5 space-y-1.5">
                      <div className="flex items-center justify-between gap-2 text-xs">
                        <span className="truncate font-semibold text-[#f8fafc]">{tk.name}</span>
                        <span className={`font-mono text-[10px] shrink-0 ${tk.status === 'done' ? 'text-[#56e5a9]' : tk.status === 'error' ? 'text-[#ffb4ab]' : 'text-[#7bd0ff]'}`}>
                          {tk.status === 'done' ? t.setup.queueDone : tk.status === 'queued' ? t.setup.queueQueued : tk.status === 'paused' ? t.setup.queuePaused : tk.status === 'error' ? t.setup.queueError : `${pct}% • ${tk.speed_mbps} MB/s`}
                        </span>
                      </div>
                      <div className="h-1.5 rounded bg-[#151d30] overflow-hidden">
                        <div className={`h-full ${tk.status === 'error' ? 'bg-[#ef4444]' : tk.status === 'done' ? 'bg-[#10b981]' : 'bg-[#f59e0b]'}`} style={{ width: `${tk.status === 'done' ? 100 : pct}%` }} />
                      </div>
                      <div className="flex items-center justify-between gap-2 font-mono text-[10px] text-[#94a3b8]">
                        <span>{fmtBytes(tk.downloaded_bytes)} / {fmtBytes(tk.total_bytes)}</span>
                        <div className="flex items-center gap-1">
                          {(tk.status === 'downloading' || tk.status === 'queued') && (
                            <button onClick={() => pauseTask(tk.id)} className="rounded border border-[#334155] px-1.5 py-0.5"><Pause className="inline h-2.5 w-2.5" /></button>
                          )}
                          {(tk.status === 'error' || tk.status === 'paused') && (
                            <button onClick={() => retryTask(tk.id)} className="rounded border border-[#f59e0b]/40 px-1.5 py-0.5 text-[#ffc174]"><RotateCcw className="inline h-2.5 w-2.5" /></button>
                          )}
                          <button onClick={() => cancelTask(tk.id)} className="rounded border border-[#334155] px-1.5 py-0.5"><X className="inline h-2.5 w-2.5" /></button>
                        </div>
                      </div>
                      {tk.mirror_note && tk.status === 'downloading' && (
                        <div className="font-mono text-[9.5px] text-[#38bdf8] truncate">
                          {tk.mirror_note}
                        </div>
                      )}
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-mono text-[10px] text-[#7bd0ff]" title={joinTargetPath(snap.usb_root, tk.rel_path)}>
                          📁 {joinTargetPath(snap.usb_root, tk.rel_path)}
                        </span>
                        {tk.status === 'done' && (
                          <button
                            onClick={() => revealInFolder(tk.rel_path)}
                            className="shrink-0 rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#7bd0ff]"
                          >
                            {lang === 'en' ? 'Folder' : 'Klasör'}
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* TAB 3: Profiles 16-512G + Recipe Export/Import */}
      {tab === 'profiles' && (
        <div className="space-y-4">
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 className="text-sm font-bold text-[#f8fafc]">{t.setup.profilesTitle}</h3>
                <p className="text-xs text-[#94a3b8]">
                  {t.setup.profilesDesc}{' '}
                  {lang === 'en'
                    ? '(Every kit automatically bundles all Linux+Windows engines: Kiwix, KoboldCpp, Python 3.12, OCR & Argos + leaves ~10% free space and auto-seals SIGINAK_DISK.json upon completion.)'
                    : '(Tüm kitlere Linux+Windows Kiwix, KoboldCpp, Python 3.12, OCR ve Argos motorları otomatik dahildir + ~%10 boş alan bırakılır ve bittiğinde SIGINAK_DISK.json mühürlenir.)'}
                </p>
              </div>
              <div className="flex gap-1.5">
                {([
                  ['both', '🇹🇷+🇬🇧 TR + EN'],
                  ['tr', lang === 'en' ? '🇹🇷 Turkish Focus' : '🇹🇷 Türkçe Odaklı'],
                  ['en', lang === 'en' ? '🇬🇧 English Focus' : '🇬🇧 İngilizce Odaklı'],
                ] as const).map(([l, lbl]) => (
                  <button
                    key={l}
                    onClick={() => setKitLang(l)}
                    className={`rounded border px-3 py-1.5 text-xs font-bold ${
                      kitLang === l ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#0b1120] text-[#94a3b8]'
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            <div className="rounded-lg border border-[#1e293b] bg-[#0b1120] px-3 py-2 flex flex-wrap items-center justify-between gap-2 text-[11px]">
              <div className="flex flex-wrap items-center gap-2 font-mono">
                <span className="text-[#94a3b8]">{lang === 'en' ? 'Cross-Platform Engines (All Kits):' : 'Çapraz Platform Motorlar (Tüm Kitlerde):'}</span>
                {[
                  ['Kiwix', snap.runtime?.has_kiwix_lin && snap.runtime?.has_kiwix_win],
                  ['KoboldCpp AI', snap.runtime?.has_kobold_lin && snap.runtime?.has_kobold_win],
                  ['Whisper STT', snap.runtime?.has_whisper ?? snap.services.has_whisper],
                  ['Piper TTS', snap.runtime?.has_piper_tts ?? snap.services.has_tts],
                  ['Python+PyMuPDF', snap.runtime?.has_python_lin && snap.runtime?.has_python_win],
                  ['Argos EN↔TR', snap.runtime?.has_argos_models],
                  ['OCR Tessdata', snap.runtime?.has_tessdata],
                  [lang === 'en' ? 'Map Atlas' : 'Harita Atlas', snap.runtime?.has_web_harita],
                ].map(([lbl, ok]) => (
                  <span key={String(lbl)} className={`rounded px-1.5 py-0.5 border ${ok ? 'border-[#10b981]/40 bg-[#10b981]/10 text-[#56e5a9]' : 'border-[#f59e0b]/40 bg-[#f59e0b]/10 text-[#ffc174]'}`}>
                    {String(lbl)} {ok ? '✓' : (lang === 'en' ? 'Missing' : 'Eksik')}
                  </span>
                ))}
              </div>
              {snap.runtime?.kit_tier && (
                <span className="font-mono text-[#7bd0ff]">
                  {lang === 'en' ? 'Disk Profile:' : 'Disk Profili:'} {snap.runtime.kit_tier.toUpperCase()} {(snap.runtime.kit_lang || 'both').toUpperCase()}
                  {snap.runtime.kit_completed ? (lang === 'en' ? ' (Sealed ✓)' : ' (Mühürlü ✓)') : ''}
                </span>
              )}
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
              {([
                ['16g', '14.4 GiB', lang === 'en' ? '16 GB Pocket (~14.4 GiB Usable)' : '16 GB USB (~14.4 GiB Gerçek) • Cep Kiti', lang === 'en' ? 'Wikipedia Nopic, iFixit, Medical/Water ZIMs, PDF + Argos + OCR + Qwen 4B + All Engines' : 'Resimsiz Vikipedi, iFixit, Zimgit Tıp & Su, PDF + Argos + OCR + Qwen 4B + Tüm Motorlar'],
                ['32g', '28.8 GiB', lang === 'en' ? '32 GB Field (~28.8 GiB Usable)' : '32 GB USB (~28.8 GiB Gerçek) • Standart', lang === 'en' ? 'Full Wiki TR, Top Wiki EN, Medical (MDWiki/Medline), Survival, Qwen AI & All Engines' : 'Resimli Vikipedi + Tıp (MDWiki, Medline) + Hayatta Kalma + Qwen AI + Tüm Motorlar'],
                ['64g', '57.5 GiB', lang === 'en' ? '64 GB Tactical (~57.5 GiB Usable)' : '64 GB USB (~57.5 GiB Gerçek) • Tam Donanım', lang === 'en' ? 'Gutenberg, US Army Medical, Prepper, STEM, TED & Qwen AI + All Engines' : 'Gutenberg Tarım/Tıp/Teknoloji, US Army Tıp, Prepper, TED & Qwen AI + Tüm Motorlar'],
                ['128g', '115.0 GiB', lang === 'en' ? '128 GB Extended (~115 GiB Usable)' : '128 GB USB (~115 GiB Gerçek) • Geniş Arşiv', lang === 'en' ? 'Full English Wikipedia Nopic (49 GB) + Medical/STEM/Gutenberg + Qwen 14B + All Engines' : 'İngilizce Wikipedia Resimsiz Tam (49 GB) + Tüm Tıp/STEM/Gutenberg + Qwen 14B + Motorlar'],
                ['256g', '230.0 GiB', lang === 'en' ? '256 GB Maxi (~230 GiB Usable)' : '256 GB USB (~230 GiB Gerçek) • Süper Arşiv', lang === 'en' ? 'Wikipedia EN Maxi (119 GB) + TR Wiki + All TED, Medical, Repair & AI + All Engines' : 'Wikipedia EN Resimli Tam (119 GB) + Türkçe Vikipedi + Tüm TED, Tıp, Tamir & AI'],
                ['512g', '460.0 GiB', lang === 'en' ? '512 GB Total Base (~460 GiB Usable)' : '512 GB USB (~460 GiB Gerçek) • Tam Üs', lang === 'en' ? 'Survivor Library (205 GB) + Wikipedia EN Maxi (119 GB) + All TR/TED/Med/AI + 10% Free' : 'Survivor Library (205 GB) + Wikipedia EN Maxi (119 GB) + Tüm TR/TED/Tıp/AI (~%10 boş alan)'],
                ['1024g', '931.3 GiB', lang === 'en' ? '1 TB Archive (~931 GiB Usable) • Everything' : '1 TB Disk (~931 GiB Gerçek) • Tüm Arşiv', lang === 'en' ? 'Both full Wikipedias + every survival, medical, STEM, TED, repair archive + all AI models & engines' : 'Türkçe + İngilizce tam Vikipedi + tüm hayatta kalma, tıp, STEM, TED, tamir arşivleri + tüm AI ve motorlar'],
                ['max', 'Tüm disk', lang === 'en' ? 'MAX — Whole Drive (All Content)' : 'MAX — Tüm Disk (Ne Varsa)', lang === 'en' ? 'Every downloadable package in the catalog; real free space (minus 10% reserve) is checked at download time' : 'Katalogdaki indirilebilir her paket; indirme anında gerçek boş alan (%10 rezerv sonrası) kontrol edilir'],
              ] as const).map(([k, realLabel, title, fallbackDesc]) => {
                const sol = presetsMap[k];
                const totPct = sol && sol.total_mb > 0 ? Math.min(100, Math.round((sol.installed_mb / sol.total_mb) * 100)) : 0;
                const isDiskTier = snap.runtime?.kit_tier === k;
                const isMax = k === 'max';
                const realGbStr = isMax
                  ? (lang === 'en' ? 'Entire disk' : 'Diskin tamamı')
                  : sol?.real_usb_mb ? fmtGiB(sol.real_usb_mb) : realLabel;
                const maxTargetStr = isMax
                  ? (lang === 'en' ? 'Free space −10%' : 'Boş alan −%10')
                  : sol?.budget_mb ? fmtGiB(sol.budget_mb) : realLabel;
                return (
                  <div
                    key={k}
                    className={`rounded-lg border p-4 flex flex-col justify-between space-y-3 ${
                      isDiskTier || tier === k ? 'border-[#f59e0b] bg-[#f59e0b]/10' : 'border-[#334155] bg-[#0b1120]'
                    }`}
                  >
                    <div className="space-y-2">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-mono text-sm font-bold text-[#ffc174]">
                          {tierRetailLabel(k)} • {kitLang === 'both' ? 'TR+EN' : kitLang.toUpperCase()}
                        </span>
                        <div className="flex items-center gap-1.5">
                          {isDiskTier && (
                            <span className="rounded bg-[#10b981]/20 border border-[#10b981]/40 px-1.5 py-0.5 font-mono text-[9px] font-bold text-[#56e5a9]">
                              {snap.runtime.kit_completed ? (lang === 'en' ? 'ON DISK ✓' : 'DİSKTE ✓') : (lang === 'en' ? 'PARTIAL' : 'KISMİ')}
                            </span>
                          )}
                          <span className="rounded bg-[#111827] border border-[#334155] px-2 py-0.5 font-mono text-[11px] font-bold text-[#7bd0ff]">
                            {sol ? `${fmtSize(sol.total_mb)} (${sol.selected.length})` : '...'}
                          </span>
                        </div>
                      </div>
                      <div className="text-xs font-bold text-[#f8fafc]">{title}</div>
                      <div className="text-[10px] font-mono text-[#64748b]">
                        {isMax
                          ? (lang === 'en'
                              ? `Retail: whole drive • Real usable: actual free space • Kit target: ${maxTargetStr}`
                              : `Etiket: tüm disk • Gerçek kullanılabilir: mevcut boş alan • Kit sınırı: ${maxTargetStr}`)
                          : (lang === 'en'
                              ? `${tierRetailLabel(k)} retail → real usable ~${realGbStr} • Kit target (≤90%): ${maxTargetStr}`
                              : `${tierRetailLabel(k)} etiket → gerçek kullanılabilir ~${realGbStr} • Kit sınırı (≤%90): ${maxTargetStr}`)}
                      </div>
                      <p className="text-[11px] text-[#94a3b8] leading-relaxed">
                        {sol?.highlights?.length ? `${lang === 'en' ? 'Core:' : 'Ana içerik:'} ${sol.highlights.slice(0, 4).join(' • ')}` : fallbackDesc}
                      </p>
                      {sol && (
                        <div className="space-y-1 pt-1">
                          <div className="h-1.5 w-full rounded bg-[#1e293b] overflow-hidden">
                            <div className="h-full bg-[#10b981]" style={{ width: `${totPct}%` }} />
                          </div>
                          <div className="flex items-center justify-between font-mono text-[10px]">
                            <span className="text-[#56e5a9]">{lang === 'en' ? 'Installed:' : 'Kurulu:'} {fmtSize(sol.installed_mb)}</span>
                            <span className={sol.missing_mb > 0 ? 'text-[#ffc174]' : 'text-[#56e5a9]'}>
                              {sol.missing_mb > 0
                                ? (lang === 'en' ? `Missing: ${fmtSize(sol.missing_mb)} (${sol.missing_ids.length})` : `İndirilecek: ${fmtSize(sol.missing_mb)} (${sol.missing_ids.length})`)
                                : (lang === 'en' ? '100% Ready ✓' : 'Tamamı Kurulu ✓')}
                            </span>
                          </div>
                        </div>
                      )}
                    </div>
                    <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                      <button
                        onClick={() => startPresetDirect(k, kitLang)}
                        className="rounded bg-[#f59e0b] py-2 px-2 text-[11px] font-bold text-[#0b1120] hover:bg-[#fbbf24]"
                      >
                        {sol && sol.missing_ids.length === 0
                          ? (lang === 'en' ? 'Seal Manifest ✓' : 'Manifesti Mühürle ✓')
                          : (lang === 'en' ? 'Install Missing Now' : 'Eksikleri Hemen Kur')}
                      </button>
                      <button
                        onClick={() => loadPresetAndOpenCatalog(k, kitLang)}
                        className="rounded border border-[#38bdf8]/50 bg-[#38bdf8]/15 py-2 px-2 text-[11px] font-semibold text-[#7bd0ff] hover:bg-[#38bdf8]/25"
                      >
                        {lang === 'en' ? 'Inspect List' : 'Katalogda İncele'}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-wrap items-center justify-between gap-3">
            <span className="text-xs font-bold text-[#cbd5e1]">{t.setup.packShareTitle}</span>
            <div className="flex gap-2">
              <button onClick={exportPack} className="rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#e2e8f0] hover:border-[#f59e0b]">
                <FileDown className="inline h-3.5 w-3.5 mr-1 text-[#f59e0b]" />{t.setup.packExport}
              </button>
              <button onClick={() => fileRef.current?.click()} className="rounded border border-[#334155] bg-[#0b1120] px-3 py-1.5 text-xs font-semibold text-[#e2e8f0] hover:border-[#38bdf8]">
                <FileUp className="inline h-3.5 w-3.5 mr-1 text-[#38bdf8]" />{t.setup.packImport}
              </button>
              <input ref={fileRef} type="file" accept=".siginakpack,.json" onChange={importPack} className="hidden" />
            </div>
          </div>
        </div>
      )}

      {tab === 'recovery' && <RecoveryUsbPanel isEn={lang === 'en'} />}
      {tab === 'clone_diag' && (
        <DiskCloneUpdateDiagPanel
          snap={snap}
          isEn={lang === 'en'}
          onRefresh={onRefresh}
          initialSub={diagSub}
        />
      )}
    </div>
  );
}
