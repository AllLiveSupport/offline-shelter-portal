import { useEffect, useMemo, useState } from 'react';
import {
  AlertCircle, BookOpen, CheckCircle2, ClipboardList, Clock, Download,
  Feather, FileCheck2, MapPin, Pencil, Pin, Plus, Save, Sparkles, StickyNote, Trash2, Users, XCircle
} from 'lucide-react';
import { useLang } from '../i18n';
import { OfflineVoiceMic } from '../components/OfflineVoiceMic';
import { FieldOpsFormsPanel } from '../components/FieldOpsFormsPanel';
import { MapFieldJournalPanel } from '../components/MapFieldJournalPanel';
import { DocStudioPanel } from '../components/DocStudioPanel';
import type { SystemSnapshot } from '../types';

export type TaskStatus = 'planned' | 'active' | 'done' | 'failed';
export type TaskPriority = 'CRIT' | 'HIGH' | 'NORM';

export interface OpsTask {
  id: number;
  title: string;
  category: string;
  priority: TaskPriority;
  status: TaskStatus;
  reason?: string;
  created_at: string;
  updated_at: string;
}

export interface JournalEntry {
  id: number;
  date_label: string;
  title: string;
  location?: string;
  mood: string;
  body: string;
}

export interface QuickNote {
  id: number;
  title: string;
  content: string;
  pinned: boolean;
  ts: string;
}

export interface JournalStore {
  tasks: OpsTask[];
  entries: JournalEntry[];
  notes: QuickNote[];
  updated_at: number;
}

function nowFmt(isEn = false) {
  return new Date().toLocaleString(isEn ? 'en-US' : 'tr-TR', {
    year: 'numeric', month: '2-digit', day: '2-digit',
    hour: '2-digit', minute: '2-digit',
  });
}

const STARTER_TASKS: Omit<OpsTask, 'id' | 'created_at' | 'updated_at'>[] = [
  { title: 'Ana gaz, elektrik sigortası ve su vanasını kontrol et / kapat', category: 'Barınak & Güvenlik', priority: 'CRIT', status: 'planned' },
  { title: 'Aile bireyleri yoklaması yap ve güvenli toplanma alanına geç', category: 'İletişim & Aile', priority: 'CRIT', status: 'planned' },
  { title: 'Kişi başı günlük 3–4 litre temiz içme suyu ve klor stoğunu ayır', category: 'Su & Gıda', priority: 'HIGH', status: 'planned' },
  { title: 'Acil çantası, powerbank, kimlik kopyaları ve reçeteli ilaçları tek noktaya al', category: 'Tıp & Çanta', priority: 'HIGH', status: 'planned' },
  { title: 'Telsiz PMR Kanal 8 / AFAD anons frekansını dinlemeye al ve nöbet çizelgesi kur', category: 'İletişim & Aile', priority: 'NORM', status: 'planned' },
];

const STARTER_TASKS_EN: Omit<OpsTask, 'id' | 'created_at' | 'updated_at'>[] = [
  { title: 'Check & shut off main gas valve, electric breaker and water supply', category: 'Shelter & Safety', priority: 'CRIT', status: 'planned' },
  { title: 'Account for all family members and move to safe rally point', category: 'Comms & Family', priority: 'CRIT', status: 'planned' },
  { title: 'Reserve 3–4 L drinking water per person/day + chlorine dropper supply', category: 'Water & Food', priority: 'HIGH', status: 'planned' },
  { title: 'Stage 72h Go-Bag, powerbank, ID copies and prescription meds together', category: 'Medical & Kit', priority: 'HIGH', status: 'planned' },
  { title: 'Monitor PMR Ch 8 / emergency FM broadcast and establish watch shift log', category: 'Comms & Family', priority: 'NORM', status: 'planned' },
];

export function OpsJournalPage({
  snap,
  visible = true,
  initialTab,
  onOpenMapPin,
}: {
  snap: SystemSnapshot;
  visible?: boolean;
  initialTab?: { tab: 'tasks' | 'diary' | 'notes' | 'field_forms' | 'map_journal' | 'doc_studio'; nonce: number } | null;
  onOpenMapPin?: (lat: number, lon: number, note: string) => void;
}) {
  const { lang } = useLang();
  const isEn = lang === 'en';
  const [tab, setTab] = useState<'tasks' | 'diary' | 'notes' | 'field_forms' | 'map_journal' | 'doc_studio'>('tasks');
  useEffect(() => {
    if (initialTab?.tab) setTab(initialTab.tab);
  }, [initialTab]);
  const [store, setStore] = useState<JournalStore>({ tasks: [], entries: [], notes: [], updated_at: 0 });
  const [saveState, setSaveState] = useState('');

  // Task form
  const [taskTitle, setTaskTitle] = useState('');
  const [taskCat, setTaskCat] = useState(isEn ? 'Shelter & Safety' : 'Barınak & Güvenlik');
  const [taskPrio, setTaskPrio] = useState<TaskPriority>('HIGH');
  const [taskReason, setTaskReason] = useState('');
  const [taskFilter, setTaskFilter] = useState<'all' | TaskStatus>('all');
  const [editingTaskId, setEditingTaskId] = useState<number | null>(null);
  const [editingTaskTitle, setEditingTaskTitle] = useState('');

  // Diary / Memory Book form
  const [entryTitle, setEntryTitle] = useState('');
  const [entryLoc, setEntryLoc] = useState('');
  const [entryMood, setEntryMood] = useState(isEn ? 'Resilient / Focused' : 'Dirençli / Odaklı');
  const [entryBody, setEntryBody] = useState('');
  const [editingEntryId, setEditingEntryId] = useState<number | null>(null);

  // Notes form
  const [noteTitle, setNoteTitle] = useState('');
  const [noteContent, setNoteContent] = useState('');
  const [editingNoteId, setEditingNoteId] = useState<number | null>(null);

  const persistStore = async (next: JournalStore, label?: string) => {
    setStore(next);
    try { localStorage.setItem('siginak_journal_cache', JSON.stringify(next)); } catch {}
    try {
      const r = await fetch('/api/journal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(next),
      });
      const j = await r.json();
      if (j.ok) {
        setSaveState(label || (isEn ? 'Saved to disk (SIGINAK_DURUM/gunluk_gorevler.json)' : 'Diske kaydedildi (SIGINAK_DURUM/gunluk_gorevler.json)'));
      } else {
        setSaveState(`${isEn ? 'Error' : 'Hata'}: ${j.error || (isEn ? 'disk write error' : 'disk yazma hatası')}`);
      }
    } catch {
      setSaveState(isEn ? 'Cached locally (disk retry pending)' : 'Geçici kaydedildi');
    }
  };

  const loadJournal = () => {
    fetch('/api/journal')
      .then((r) => r.json())
      .then((j) => {
        if (j && (Array.isArray(j.tasks) || Array.isArray(j.entries) || Array.isArray(j.notes))) {
          setStore({
            tasks: j.tasks || [],
            entries: j.entries || [],
            notes: j.notes || [],
            updated_at: j.updated_at || 0,
          });
        }
      })
      .catch(() => {
        try {
          const cached = JSON.parse(localStorage.getItem('siginak_journal_cache') || 'null');
          if (cached) setStore(cached);
        } catch {}
      });
  };

  useEffect(() => {
    loadJournal();
  }, [snap.usb_root, visible]);

  useEffect(() => {
    const onReload = () => loadJournal();
    const onOpenNotes = () => {
      loadJournal();
      setTab('notes');
    };
    window.addEventListener('siginak-refresh', onReload);
    window.addEventListener('siginak-journal-updated', onReload);
    window.addEventListener('siginak-open-notes', onOpenNotes);
    return () => {
      window.removeEventListener('siginak-refresh', onReload);
      window.removeEventListener('siginak-journal-updated', onReload);
      window.removeEventListener('siginak-open-notes', onOpenNotes);
    };
  }, []);

  const addTask = () => {
    if (!taskTitle.trim()) return;
    const ts = nowFmt(isEn);
    const item: OpsTask = {
      id: Date.now(),
      title: taskTitle.trim(),
      category: taskCat,
      priority: taskPrio,
      status: 'planned',
      reason: taskReason.trim() || undefined,
      created_at: ts,
      updated_at: ts,
    };
    persistStore({ ...store, tasks: [item, ...store.tasks] });
    setTaskTitle('');
    setTaskReason('');
  };

  const setTaskStatus = (id: number, status: TaskStatus) => {
    let reasonPrompt: string | undefined;
    const target = store.tasks.find((t) => t.id === id);
    if (status === 'failed' && target && !target.reason) {
      reasonPrompt = isEn ? 'Blocked / Not completed — tap note to specify reason' : 'Yapılamadı — engel/neden notu ekleyebilirsiniz';
    }
    const nextTasks = store.tasks.map((t) =>
      t.id === id
        ? { ...t, status, reason: reasonPrompt && !t.reason ? reasonPrompt : t.reason, updated_at: nowFmt(isEn) }
        : t
    );
    persistStore({ ...store, tasks: nextTasks });
  };

  const updateTaskReason = (id: number, reason: string) => {
    persistStore({
      ...store,
      tasks: store.tasks.map((t) => (t.id === id ? { ...t, reason, updated_at: nowFmt(isEn) } : t)),
    });
  };

  const saveEditedTaskTitle = (id: number) => {
    const clean = editingTaskTitle.trim();
    setEditingTaskId(null);
    if (!clean) return;
    persistStore({
      ...store,
      tasks: store.tasks.map((t) => (t.id === id ? { ...t, title: clean, updated_at: nowFmt(isEn) } : t)),
    });
  };

  const addStarterPack = () => {
    const ts = nowFmt(isEn);
    const existingTitles = new Set(store.tasks.map((t) => t.title));
    const list = isEn ? STARTER_TASKS_EN : STARTER_TASKS;
    const added: OpsTask[] = list
      .filter((s) => !existingTitles.has(s.title))
      .map((s, idx) => ({ ...s, id: Date.now() + idx, created_at: ts, updated_at: ts }));
    if (!added.length) return;
    persistStore({ ...store, tasks: [...added, ...store.tasks] }, isEn ? 'Emergency checklist template added.' : 'Acil görev şablonları eklendi & diske yazıldı.');
  };

  const saveDiaryEntry = () => {
    if (!entryBody.trim() && !entryTitle.trim()) return;
    const title = entryTitle.trim() || (isEn ? 'Daily Field Record' : 'Günün Saha & Anı Kaydı');
    if (editingEntryId) {
      const nextEntries = store.entries.map((e) =>
        e.id === editingEntryId
          ? { ...e, title, location: entryLoc.trim(), mood: entryMood, body: entryBody.trim() }
          : e
      );
      persistStore({ ...store, entries: nextEntries }, isEn ? 'Memory entry updated on disk.' : 'Anı kaydı güncellendi.');
      setEditingEntryId(null);
    } else {
      const item: JournalEntry = {
        id: Date.now(),
        date_label: nowFmt(isEn),
        title,
        location: entryLoc.trim(),
        mood: entryMood,
        body: entryBody.trim(),
      };
      persistStore({ ...store, entries: [item, ...store.entries] }, isEn ? 'Journal entry saved to disk.' : 'Günlük/Anı sayfası diske kaydedildi.');
    }
    setEntryTitle('');
    setEntryLoc('');
    setEntryBody('');
  };

  const addNote = () => {
    if (!noteContent.trim() && !noteTitle.trim()) return;
    const title = noteTitle.trim() || (isEn ? 'Reminder' : 'Hatırlatma');
    if (editingNoteId) {
      const nextNotes = store.notes.map((n) =>
        n.id === editingNoteId ? { ...n, title, content: noteContent.trim(), ts: nowFmt(isEn) } : n
      );
      persistStore({ ...store, notes: nextNotes }, isEn ? 'Note updated on disk.' : 'Not güncellendi.');
      setEditingNoteId(null);
    } else {
      const item: QuickNote = {
        id: Date.now(),
        title,
        content: noteContent.trim(),
        pinned: true,
        ts: nowFmt(isEn),
      };
      persistStore({ ...store, notes: [item, ...store.notes] });
    }
    setNoteTitle('');
    setNoteContent('');
  };

  const exportMemoryBookHtml = () => {
    const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    const html = `<!DOCTYPE html><html lang="${lang}"><head><meta charset="utf-8"><title>${isEn ? 'SHELTER — Field Memory Book & Operations Log' : 'SIĞINAK — Anı Kitabı & Operasyon Kaydı'}</title>
<style>body{font-family:Georgia,serif;max-width:780px;margin:40px auto;padding:0 20px;color:#1e293b;line-height:1.7;background:#faf8f5}
h1{border-bottom:2px solid #b45309;padding-bottom:8px;color:#0f172a} .meta{color:#64748b;font-size:13px;font-family:sans-serif}
.entry{margin:28px 0;padding:18px 22px;background:#fff;border-left:4px solid #d97706;box-shadow:0 2px 10px rgba(0,0,0,.05)}
.badge{display:inline-block;padding:2px 8px;border-radius:4px;font:12px sans-serif;background:#fef3c7;color:#92400e}
table{width:100%;border-collapse:collapse;font:13px sans-serif;margin-top:16px} td,th{border:1px solid #cbd5e1;padding:6px 8px;text-align:left}</style></head>
<body><h1>${isEn ? 'Shelter Memory Book & Disaster Response Log' : 'Sığınak Anı Kitabı &amp; Afet Müdahale Günlüğü'}</h1>
<p class="meta">${isEn ? 'Exported' : 'Dışa Aktarım'}: ${esc(nowFmt(isEn))} • ${isEn ? 'Disk' : 'Disk'}: ${esc(snap.usb_root)}</p>
<h2>${isEn ? `1. Diary & Memories (${store.entries.length})` : `1. Günlük &amp; Anılar (${store.entries.length})`}</h2>
${store.entries.slice().reverse().map((e) => `<div class="entry"><div class="meta">${esc(e.date_label)}${e.location ? ` • ${esc(e.location)}` : ''} <span class="badge">${esc(e.mood)}</span></div><h2>${esc(e.title)}</h2><p>${esc(e.body).replace(/\n/g, '<br>')}</p></div>`).join('')}
<h2>${isEn ? `2. Action Checklist & Tasks (${store.tasks.length})` : `2. Yapılacaklar &amp; Tamamlanan Görevler (${store.tasks.length})`}</h2>
<table><tr><th>${isEn ? 'Status' : 'Durum'}</th><th>${isEn ? 'Priority' : 'Öncelik'}</th><th>${isEn ? 'Task' : 'Görev'}</th><th>${isEn ? 'Note / Obstacle' : 'Not / Engel'}</th></tr>
${store.tasks.map((t) => `<tr><td>${t.status.toUpperCase()}</td><td>${t.priority}</td><td>${esc(t.title)}</td><td>${esc(t.reason || '')}</td></tr>`).join('')}
</table></body></html>`;
    const url = URL.createObjectURL(new Blob([html], { type: 'text/html;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `${isEn ? 'shelter_memory_book' : 'siginak_ani_kitabi'}_${new Date().toISOString().slice(0, 10)}.html`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  const counts = useMemo(() => {
    const c = { planned: 0, active: 0, done: 0, failed: 0 };
    for (const t of store.tasks) c[t.status] = (c[t.status] || 0) + 1;
    return c;
  }, [store.tasks]);

  const visibleTasks = useMemo(
    () => (taskFilter === 'all' ? store.tasks : store.tasks.filter((t) => t.status === taskFilter)),
    [store.tasks, taskFilter]
  );

  const pct = store.tasks.length ? Math.round((counts.done / store.tasks.length) * 100) : 0;

  return (
    <div className="space-y-4">
      {/* Header */}
      <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="rounded-lg bg-[#f59e0b]/15 p-2.5 text-[#f59e0b] border border-[#f59e0b]/30">
            <BookOpen className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-[#f8fafc]">
              {isEn ? 'Emergency Tasks, Survival Logbook & Memory Book (Disk-First)' : 'Ne Yapılacaktı / Ne Oldu — Görev Panosu, Günlük & Anı Kitabı'}
            </h2>
            <p className="text-xs text-[#94a3b8]">
              {isEn
                ? `All tasks, unfinished obstacles, diary entries & reminders are stored directly on disk (${snap.usb_root}/SIGINAK_DURUM/).`
                : `Tüm görevler, yapılan/yapılamayan adımlar, anılar ve hatırlatmalar doğrudan harici diskinize yazılır (${snap.usb_root}/SIGINAK_DURUM/).`}
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1.5 text-xs font-semibold">
          <button
            onClick={() => setTab('tasks')}
            className={`rounded border px-3 py-1.5 ${tab === 'tasks' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <ClipboardList className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Tasks (${store.tasks.length})` : `Görev Takibi (${store.tasks.length})`}
          </button>
          <button
            onClick={() => setTab('diary')}
            className={`rounded border px-3 py-1.5 ${tab === 'diary' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Feather className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Memory Book (${store.entries.length})` : `Günlük & Anı Kitabı (${store.entries.length})`}
          </button>
          <button
            onClick={() => setTab('notes')}
            className={`rounded border px-3 py-1.5 ${tab === 'notes' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <StickyNote className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? `Reminders (${store.notes.length})` : `Notlar & Hatırlatmalar (${store.notes.length})`}
          </button>
          <button
            onClick={() => setTab('field_forms')}
            className={`rounded border px-3 py-1.5 ${tab === 'field_forms' ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <Users className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Sahana / Kobo Field Forms' : 'Sahana / Kobo Saha Formları'}
          </button>
          <button
            onClick={() => setTab('map_journal')}
            className={`rounded border px-3 py-1.5 ${tab === 'map_journal' ? 'border-[#38bdf8] bg-[#38bdf8] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <MapPin className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Map Field Journal' : 'Harita Saha Günlüğü'}
          </button>
          <button
            onClick={() => setTab('doc_studio')}
            className={`rounded border px-3 py-1.5 ${tab === 'doc_studio' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
          >
            <FileCheck2 className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Document & PDF Studio' : 'Resmi Belge & Tutanak'}
          </button>
          <button
            onClick={exportMemoryBookHtml}
            className="rounded border border-[#10b981]/40 bg-[#10b981]/15 px-3 py-1.5 text-[#56e5a9]"
            title={isEn ? 'Export printable HTML Memory Book' : 'Basılabilir Anı Kitabı & Görev Raporu İndir (.html)'}
          >
            <Download className="inline h-3.5 w-3.5 mr-1" />
            {isEn ? 'Export Book' : 'Kitap Olarak İndir'}
          </button>
        </div>
      </div>

      {saveState && (
        <div className="flex items-center justify-between rounded border border-[#10b981]/40 bg-[#10b981]/10 px-3 py-1.5 text-xs text-[#56e5a9]">
          <span><Save className="inline h-3.5 w-3.5 mr-1.5" />{saveState}</span>
          <button onClick={() => setSaveState('')} className="font-bold">×</button>
        </div>
      )}

      {tab === 'tasks' && (
        <div className="space-y-4">
          {/* KPIs + Progress */}
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-5 text-xs">
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-3">
              <div className="text-[#94a3b8]">{isEn ? 'Planned' : 'Yapılacaktı (Plan)'}</div>
              <div className="mt-1 font-mono text-xl font-black text-[#7bd0ff]">{counts.planned}</div>
            </div>
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-3">
              <div className="text-[#94a3b8]">{isEn ? 'In Progress' : 'Devam Ediyor'}</div>
              <div className="mt-1 font-mono text-xl font-black text-[#fbbf24]">{counts.active}</div>
            </div>
            <div className="rounded-lg border border-[#10b981]/40 bg-[#10b981]/10 p-3">
              <div className="text-[#56e5a9]">{isEn ? 'Completed ✓' : 'Tamamlandı ✓'}</div>
              <div className="mt-1 font-mono text-xl font-black text-[#10b981]">{counts.done}</div>
            </div>
            <div className="rounded-lg border border-[#dc2626]/40 bg-[#93000a]/20 p-3">
              <div className="text-[#ffb4ab]">{isEn ? 'Not Done / Blocked ✕' : 'Yapılamadı / Engel ✕'}</div>
              <div className="mt-1 font-mono text-xl font-black text-[#ffb4ab]">{counts.failed}</div>
            </div>
            <div className="rounded-lg border border-[#334155] bg-[#111827] p-3 col-span-2 sm:col-span-1 flex flex-col justify-between">
              <div className="flex justify-between text-[#cbd5e1]">
                <span>{isEn ? 'Readiness' : 'İlerleme'}</span>
                <span className="font-mono font-bold text-[#f59e0b]">%{pct}</span>
              </div>
              <div className="h-2.5 w-full rounded bg-[#0b1120] overflow-hidden mt-2">
                <div className="h-full bg-[#10b981] transition-all" style={{ width: `${pct}%` }} />
              </div>
            </div>
          </div>

          {/* Add Task Card */}
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-3 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-bold text-sm text-[#f8fafc]">{isEn ? 'New Emergency Action / Task' : 'Yeni Acil Durum Görevi Ekle'}</span>
              <button
                onClick={addStarterPack}
                className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-3 py-1 font-semibold text-[#ffc174]"
              >
                <Sparkles className="inline h-3.5 w-3.5 mr-1" />
                {isEn ? 'Load Disaster Starter Checklist' : 'Afet İlk Müdahale Şablonlarını Ekle'}
              </button>
            </div>
            <div className="grid grid-cols-1 gap-2 md:grid-cols-12">
              <input
                value={taskTitle}
                onChange={(e) => setTaskTitle(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && addTask()}
                placeholder={isEn ? 'What needs to be done? e.g. Secure potable water, check generator fuel...' : 'Ne yapılacak? Örn: Jeneratör yakıtı kontrolü, ilaç stoku sayımı, vana kapatma...'}
                className="md:col-span-6 rounded border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#f8fafc]"
              />
              <select
                value={taskCat}
                onChange={(e) => setTaskCat(e.target.value)}
                className="md:col-span-3 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-2 text-[#cbd5e1]"
              >
                <option value="Barınak & Güvenlik">{isEn ? 'Shelter & Safety' : 'Barınak & Güvenlik'}</option>
                <option value="Su & Gıda">{isEn ? 'Water & Food' : 'Su & Gıda'}</option>
                <option value="Tıp & Çanta">{isEn ? 'Medical & Go-Bag' : 'Tıp & İlk Yardım'}</option>
                <option value="İletişim & Aile">{isEn ? 'Comms & Family' : 'İletişim & Aile'}</option>
                <option value="Tahliye & Rota">{isEn ? 'Evacuation & Logistics' : 'Tahliye & Lojistik'}</option>
              </select>
              <select
                value={taskPrio}
                onChange={(e) => setTaskPrio(e.target.value as TaskPriority)}
                className="md:col-span-2 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-2 font-mono text-[#ffc174]"
              >
                <option value="CRIT">{isEn ? 'CRITICAL' : 'KRİTİK'}</option>
                <option value="HIGH">{isEn ? 'HIGH' : 'YÜKSEK'}</option>
                <option value="NORM">{isEn ? 'NORMAL' : 'NORMAL'}</option>
              </select>
              <button onClick={addTask} className="md:col-span-1 rounded bg-[#f59e0b] px-3 py-2 font-bold text-[#0b1120]">
                <Plus className="inline h-4 w-4" />
              </button>
            </div>
            <input
              value={taskReason}
              onChange={(e) => setTaskReason(e.target.value)}
              placeholder={isEn ? 'Optional detail, assigned person, or obstacle note...' : 'Opsiyonel detay, sorumlu kişi veya neden/engel açıklaması...'}
              className="w-full rounded border border-[#1e293b] bg-[#0b1120] px-3 py-1.5 text-[#94a3b8]"
            />
          </div>

          {/* Filter Pills */}
          <div className="flex flex-wrap gap-1.5 text-xs">
            {[
              ['all', isEn ? 'All' : 'Tümü'],
              ['planned', isEn ? 'Planned' : 'Yapılacaktı'],
              ['active', isEn ? 'In Progress' : 'Devam Eden'],
              ['done', isEn ? 'Done ✓' : 'Oldu / Tamamlandı ✓'],
              ['failed', isEn ? 'Failed / Blocked ✕' : 'Olmadı / Yapılamadı ✕'],
            ].map(([id, lbl]) => (
              <button
                key={id}
                onClick={() => setTaskFilter(id as any)}
                className={`rounded border px-3 py-1 font-semibold ${taskFilter === id ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] bg-[#111827] text-[#cbd5e1]'}`}
              >
                {lbl}
              </button>
            ))}
          </div>

          {/* Task Cards */}
          <div className="space-y-2">
            {visibleTasks.map((t) => (
              <div key={t.id} className="rounded-lg border border-[#334155] bg-[#111827] p-3.5 text-xs space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                      t.priority === 'CRIT' ? 'bg-[#dc2626] text-white' : t.priority === 'HIGH' ? 'bg-[#f59e0b] text-[#0b1120]' : 'bg-[#334155] text-[#cbd5e1]'
                    }`}>{t.priority}</span>
                    <span className="rounded border border-[#1e293b] bg-[#0b1120] px-2 py-0.5 text-[10px] text-[#7bd0ff]">{t.category}</span>
                    {editingTaskId === t.id ? (
                      <input
                        autoFocus
                        value={editingTaskTitle}
                        onChange={(e) => setEditingTaskTitle(e.target.value)}
                        onKeyDown={(e) => { if (e.key === 'Enter') saveEditedTaskTitle(t.id); if (e.key === 'Escape') setEditingTaskId(null); }}
                        onBlur={() => saveEditedTaskTitle(t.id)}
                        className="rounded border border-[#38bdf8] bg-[#0b1120] px-2 py-0.5 text-sm font-bold text-[#f8fafc] min-w-[220px]"
                      />
                    ) : (
                      <span className={`font-bold text-sm ${t.status === 'done' ? 'line-through text-[#64748b]' : 'text-[#f8fafc]'}`}>{t.title}</span>
                    )}
                    <button
                      onClick={() => { setEditingTaskId(t.id); setEditingTaskTitle(t.title); }}
                      className="rounded p-0.5 text-[#64748b] hover:text-[#7bd0ff]"
                      title={isEn ? 'Edit task title' : 'Görev başlığını düzenle'}
                    >
                      <Pencil className="h-3 w-3" />
                    </button>
                  </div>
                  <div className="flex flex-wrap items-center gap-1">
                    <button onClick={() => setTaskStatus(t.id, 'planned')} className={`rounded px-2 py-1 border ${t.status === 'planned' ? 'border-[#38bdf8] bg-[#38bdf8]/20 text-[#7bd0ff]' : 'border-[#334155] text-[#94a3b8]'}`}>
                      <Clock className="inline h-3 w-3 mr-1" />Plan
                    </button>
                    <button onClick={() => setTaskStatus(t.id, 'active')} className={`rounded px-2 py-1 border ${t.status === 'active' ? 'border-[#f59e0b] bg-[#f59e0b]/20 text-[#ffc174]' : 'border-[#334155] text-[#94a3b8]'}`}>
                      <AlertCircle className="inline h-3 w-3 mr-1" />{isEn ? 'Active' : 'Devam'}
                    </button>
                    <button onClick={() => setTaskStatus(t.id, 'done')} className={`rounded px-2 py-1 border ${t.status === 'done' ? 'border-[#10b981] bg-[#10b981] text-[#0b1120] font-bold' : 'border-[#334155] text-[#cbd5e1]'}`}>
                      <CheckCircle2 className="inline h-3 w-3 mr-1" />{isEn ? 'Done ✓' : 'Oldu ✓'}
                    </button>
                    <button onClick={() => setTaskStatus(t.id, 'failed')} className={`rounded px-2 py-1 border ${t.status === 'failed' ? 'border-[#dc2626] bg-[#dc2626] text-white font-bold' : 'border-[#334155] text-[#cbd5e1]'}`}>
                      <XCircle className="inline h-3 w-3 mr-1" />{isEn ? 'Blocked ✕' : 'Olmadı ✕'}
                    </button>
                    <button
                      onClick={() => persistStore({ ...store, tasks: store.tasks.filter((x) => x.id !== t.id) })}
                      className="rounded border border-[#334155] p-1 text-[#94a3b8] hover:text-[#ffb4ab]"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#94a3b8]">
                  <input
                    value={t.reason || ''}
                    onChange={(e) => {
                      const val = e.target.value;
                      setStore((prev) => ({
                        ...prev,
                        tasks: prev.tasks.map((x) => (x.id === t.id ? { ...x, reason: val } : x)),
                      }));
                    }}
                    onBlur={(e) => updateTaskReason(t.id, e.target.value)}
                    placeholder={t.status === 'failed'
                      ? (isEn ? 'Why was this blocked / not completed? Enter note...' : 'Neden yapılamadı / ne engel oldu? Yazıp Enter’a basın...')
                      : (isEn ? 'Add result / field note...' : 'Sonuç / saha notu ekle...')}
                    className="flex-1 rounded border border-[#1e293b] bg-[#0b1120] px-2 py-1 text-[#cbd5e1]"
                  />
                  <span className="font-mono text-[10px]">{isEn ? 'Updated' : 'Güncelleme'}: {t.updated_at}</span>
                </div>
              </div>
            ))}
            {visibleTasks.length === 0 && (
              <div className="rounded-lg border border-dashed border-[#334155] bg-[#0b1120] p-6 text-center text-xs text-[#94a3b8]">
                {isEn
                  ? 'No tasks yet. Add a task above or load the 1-click disaster starter checklist.'
                  : 'Henüz görev yok. Yukarıdan görev ekleyebilir veya hazır afet kontrol şablonlarını 1 tıkla yükleyebilirsiniz.'}
              </div>
            )}
          </div>
        </div>
      )}

      {tab === 'diary' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Writer */}
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-5 space-y-3 text-xs">
            <div className="flex items-center justify-between">
              <div className="font-bold text-sm text-[#f8fafc]">
                <Feather className="inline h-4 w-4 text-[#f59e0b] mr-1" />
                {editingEntryId
                  ? (isEn ? 'Edit Memory Entry' : 'Anı Kaydını Düzenle')
                  : (isEn ? 'New Diary / Memory Book Page' : 'Yeni Günlük / Anı Kitabı Sayfası')}
              </div>
              {editingEntryId && (
                <button onClick={() => { setEditingEntryId(null); setEntryTitle(''); setEntryBody(''); }} className="text-[#94a3b8]">
                  {isEn ? 'Cancel' : 'İptal'}
                </button>
              )}
            </div>
            <input
              value={entryTitle}
              onChange={(e) => setEntryTitle(e.target.value)}
              placeholder={isEn ? 'Page title (e.g. Day 1 — Power outage & neighborhood response)' : 'Sayfa başlığı (örn: 1. Gün — Elektrik kesintisi ve mahalle dayanışması)'}
              className="w-full rounded border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#f8fafc]"
            />
            <div className="grid grid-cols-2 gap-2">
              <input
                value={entryLoc}
                onChange={(e) => setEntryLoc(e.target.value)}
                placeholder={isEn ? 'Location / Weather...' : 'Konum / Hava durumu...'}
                className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1]"
              />
              <select
                value={entryMood}
                onChange={(e) => setEntryMood(e.target.value)}
                className="rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#ffc174]"
              >
                <option value="Dirençli / Odaklı">{isEn ? 'Resilient / Focused' : 'Dirençli / Odaklı'}</option>
                <option value="Umutlu">{isEn ? 'Hopeful' : 'Umutlu'}</option>
                <option value="Zorlu Gün">{isEn ? 'Difficult Day' : 'Zorlu Gün'}</option>
                <option value="Acil Durum">{isEn ? 'Emergency' : 'Acil Durum'}</option>
                <option value="Dayanışma & Şükür">{isEn ? 'Solidarity & Gratitude' : 'Dayanışma & Şükür'}</option>
              </select>
            </div>
            <div className="flex items-center justify-between text-[11px] text-[#94a3b8]">
              <span>{isEn ? 'Journal Body' : 'Günlük Metni'}</span>
              <OfflineVoiceMic
                compact
                isEn={isEn}
                hasWhisper={snap.services.has_whisper}
                aiAlive={snap.services.ai}
                promptHint={isEn ? 'Daily shelter journal log, resource and safety notes.' : 'Günlük sığınak olay, erzak, mahalle ve dayanışma kaydı.'}
                onTranscript={(txt) => setEntryBody((prev) => (prev.trim() ? `${prev.trim()}\n${txt}` : txt))}
              />
            </div>
            <textarea
              value={entryBody}
              onChange={(e) => setEntryBody(e.target.value)}
              placeholder={isEn
                ? 'Write what happened today, lessons learned, or personal reflections & field notes to preserve for later...'
                : 'Bugün neler yaşandı, neler öğrendiniz, gelecekte bu zor günler geçtiğinde okunacak anılarınızı veya teknik gözlemlerinizi buraya yazın...'}
              className="h-[290px] w-full rounded border border-[#334155] bg-[#0b1120] p-3 text-sm leading-relaxed text-[#f8fafc]"
            />
            <button onClick={saveDiaryEntry} className="w-full rounded bg-[#f59e0b] py-2.5 font-bold text-[#0b1120]">
              <Save className="inline h-4 w-4 mr-1" />
              {editingEntryId
                ? (isEn ? 'Save Changes to Disk' : 'Değişiklikleri Diske Kaydet')
                : (isEn ? 'Save to Diary & Disk' : 'Günlüğe & Diske Kaydet')}
            </button>
          </div>

          {/* Reader Timeline */}
          <div className="space-y-3 lg:col-span-7 max-h-[680px] overflow-y-auto">
            {store.entries.map((e) => (
              <div key={e.id} className="rounded-lg border border-[#334155] bg-[#111827] p-4 space-y-2 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#1e293b] pb-2">
                  <div>
                    <div className="font-mono text-[11px] text-[#7bd0ff]">{e.date_label}{e.location ? ` • ${e.location}` : ''}</div>
                    <h3 className="text-base font-bold text-[#f8fafc] mt-0.5">{e.title}</h3>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <span className="rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2 py-0.5 font-semibold text-[#ffc174]">{e.mood}</span>
                    <button
                      onClick={() => {
                        setEditingEntryId(e.id);
                        setEntryTitle(e.title);
                        setEntryLoc(e.location || '');
                        setEntryMood(e.mood);
                        setEntryBody(e.body);
                      }}
                      className="rounded border border-[#334155] px-2 py-1 text-[#cbd5e1] hover:border-[#38bdf8]"
                    >{isEn ? 'Edit' : 'Düzenle'}</button>
                    <button
                      onClick={() => persistStore({ ...store, entries: store.entries.filter((x) => x.id !== e.id) })}
                      className="rounded border border-[#334155] p-1 text-[#94a3b8] hover:text-[#ffb4ab]"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
                <div className="whitespace-pre-line text-sm leading-relaxed text-[#e2e8f0]">{e.body}</div>
              </div>
            ))}
            {store.entries.length === 0 && (
              <div className="rounded-lg border border-dashed border-[#334155] bg-[#0b1120] p-8 text-center text-xs text-[#94a3b8]">
                {isEn
                  ? 'No journal entries yet. Record field events anytime and export a printable memory book using the button above.'
                  : 'Henüz günlük kaydı eklenmedi. Zor zamanların kaydını tutabilir ve dilediğiniz an yukarıdaki "Kitap Olarak İndir" butonuyla kalıcı bir anı kitabı oluşturabilirsiniz.'}
              </div>
            )}
          </div>
        </div>
      )}

      {tab === 'notes' && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          <div className="rounded-lg border border-[#334155] bg-[#111827] p-4 lg:col-span-4 space-y-3 text-xs">
            <div className="flex items-center justify-between">
              <div className="font-bold text-sm text-[#f8fafc]"><Pin className="inline h-4 w-4 text-[#f59e0b] mr-1" />{editingNoteId ? (isEn ? 'Edit Note / Reminder' : 'Notu Düzenle') : (isEn ? 'Add Critical Note / Reminder' : 'Kritik Not / Hatırlatma Ekle')}</div>
              {editingNoteId && (
                <button onClick={() => { setEditingNoteId(null); setNoteTitle(''); setNoteContent(''); }} className="text-[11px] text-[#94a3b8]">
                  {isEn ? 'Cancel' : 'İptal'}
                </button>
              )}
            </div>
            <input
              value={noteTitle}
              onChange={(e) => setNoteTitle(e.target.value)}
              placeholder={isEn ? 'e.g. Family Blood Types & Prescriptions / Radio Watch' : 'Örn: Aile Kan Grupları & Reçeteler / Telsiz Saati'}
              className="w-full rounded border border-[#334155] bg-[#0b1120] px-3 py-2 text-[#f8fafc]"
            />
            <div className="flex items-center justify-between text-[11px] text-[#94a3b8]">
              <span>{isEn ? 'Note Details' : 'Not İçeriği'}</span>
              <OfflineVoiceMic
                compact
                isEn={isEn}
                hasWhisper={snap.services.has_whisper}
                aiAlive={snap.services.ai}
                promptHint={isEn ? 'Critical shelter note, coordinates, medication or radio schedule.' : 'Kritik sığınak notu, koordinat, ilaç veya telsiz nöbet saati.'}
                onTranscript={(txt) => setNoteContent((prev) => (prev.trim() ? `${prev.trim()}\n${txt}` : txt))}
              />
            </div>
            <textarea
              value={noteContent}
              onChange={(e) => setNoteContent(e.target.value)}
              placeholder={isEn
                ? 'Medication schedule, rally point MGRS coordinates, generator service intervals, watch roster...'
                : 'İlaç saatleri, buluşma noktası MGRS koordinatı, jeneratör bakım periyodu, nöbet listesi...'}
              className="h-44 w-full rounded border border-[#334155] bg-[#0b1120] p-3 text-xs leading-relaxed text-[#f8fafc]"
            />
            <button onClick={addNote} className="w-full rounded bg-[#10b981] py-2 font-bold text-[#0b1120]">
              <Plus className="inline h-4 w-4 mr-1" />{editingNoteId ? (isEn ? 'Update Note' : 'Notu Güncelle') : (isEn ? 'Pin Note to Disk' : 'Sabit Notu Diske Kaydet')}
            </button>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:col-span-8">
            {store.notes.map((n) => (
              <div key={n.id} className="rounded-lg border border-[#334155] bg-[#111827] p-3.5 text-xs space-y-2 flex flex-col justify-between">
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="font-bold text-sm text-[#7bd0ff]"><Pin className="inline h-3.5 w-3.5 mr-1 text-[#f59e0b]" />{n.title}</div>
                    <div className="flex items-center gap-1.5">
                      <button
                        onClick={() => { setEditingNoteId(n.id); setNoteTitle(n.title); setNoteContent(n.content); }}
                        className="text-[#94a3b8] hover:text-[#7bd0ff]"
                        title={isEn ? 'Edit note' : 'Düzenle'}
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </button>
                      <button
                        onClick={() => persistStore({ ...store, notes: store.notes.filter((x) => x.id !== n.id) })}
                        className="text-[#94a3b8] hover:text-[#ffb4ab]"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                  <div className="mt-2 whitespace-pre-line text-[#e2e8f0] leading-relaxed">{n.content}</div>
                </div>
                <div className="font-mono text-[10px] text-[#64748b] pt-2 border-t border-[#1e293b]">{n.ts}</div>
              </div>
            ))}
            {store.notes.length === 0 && (
              <div className="col-span-full rounded-lg border border-dashed border-[#334155] bg-[#0b1120] p-8 text-center text-xs text-[#94a3b8]">
                {isEn
                  ? 'Pin family rally points, emergency radio frequencies, and medical reminders here.'
                  : 'Aile buluşma noktaları, acil telsiz frekansları ve tıbbi hatırlatmalarınızı buraya sabitleyebilirsiniz.'}
              </div>
            )}
          </div>
        </div>
      )}

      {tab === 'field_forms' && (
        <FieldOpsFormsPanel snap={snap} isEn={isEn} onOpenMapPin={onOpenMapPin} />
      )}

      {tab === 'map_journal' && (
        <MapFieldJournalPanel isEn={isEn} hasWhisper={snap.services.has_whisper} onOpenMapPin={onOpenMapPin} />
      )}

      {tab === 'doc_studio' && (
        <DocStudioPanel isEn={isEn} />
      )}
    </div>
  );
}

