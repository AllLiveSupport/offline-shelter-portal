import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle, BatteryCharging, CalendarMinus, Download, Droplets,
  Flame, Package, Plus, RotateCcw, Sun, Trash2, Users
} from 'lucide-react';
import {
  computeLogisticsBudget, daysUntilItemExpiry, deductDailyRations,
  INITIAL_LOGISTICS_STATE, ShelterHousehold, ShelterLogisticsState,
  SupplyCategory, SupplyStockItem
} from '../utils/shelterLogistics';

export const LOGISTICS_STORAGE_KEY = 'siginak_supply_inventory';

const STARTER_ITEM_EN: Record<string, { name: string; unit: string }> = {
  st_w1: { name: '19L Drinking Water Carboy', unit: 'carboy' },
  st_w2: { name: 'Bottled Water Case (1.5L × 6)', unit: 'case' },
  st_f1: { name: 'Dry Pulses & Bulgur (1 kg)', unit: 'kg' },
  st_f2: { name: 'Canned Ready Meals & Tuna (400g)', unit: 'can' },
  st_f3: { name: 'Energy Bars / Tahini Molasses (500g)', unit: 'jar' },
  st_g1: { name: 'Camping LPG Cartridge (450g)', unit: 'canister' },
  st_g2: { name: 'Generator Fuel (Petrol/Diesel Jerrycan)', unit: 'can' },
  st_b1: { name: 'LiFePO4 Power Station', unit: 'unit' },
  st_b2: { name: 'Powerbank 20,000 mAh (74 Wh)', unit: 'pcs' },
  st_h1: { name: 'Water Chlorine Tablets / Hygiene Kit', unit: 'pack' },
};

export function ShelterLogisticsPanel({ isEn }: { isEn: boolean }) {
  const [state, setState] = useState<ShelterLogisticsState>(() => {
    try {
      const saved = localStorage.getItem(LOGISTICS_STORAGE_KEY);
      if (saved) {
        const parsed = JSON.parse(saved);
        if (parsed?.household && Array.isArray(parsed?.items)) return parsed;
      }
    } catch {}
    return INITIAL_LOGISTICS_STATE;
  });

  const [catFilter, setCatFilter] = useState<'all' | SupplyCategory>('all');
  const [newName, setNewName] = useState('');
  const [newCat, setNewCat] = useState<SupplyCategory>('food');
  const [newQty, setNewQty] = useState('2');
  const [newUnit, setNewUnit] = useState('kg');
  const [newCap, setNewCap] = useState('3400');
  const [newExp, setNewExp] = useState('');

  // Load persisted inventory from USB SIGINAK_DURUM/siginak_lojistik.json on mount
  useEffect(() => {
    fetch('/api/disk-state')
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => {
        if (j?.supply_inventory?.household && Array.isArray(j?.supply_inventory?.items)) {
          setState(j.supply_inventory);
          try { localStorage.setItem(LOGISTICS_STORAGE_KEY, JSON.stringify(j.supply_inventory)); } catch {}
        }
      })
      .catch(() => {});
  }, []);

  // Save changes cleanly to localStorage + /api/disk-state
  useEffect(() => {
    try {
      localStorage.setItem(LOGISTICS_STORAGE_KEY, JSON.stringify(state));
    } catch {}
    const t = setTimeout(() => {
      fetch('/api/disk-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ create_marker: false, supply_inventory: state }),
      }).catch(() => {});
    }, 350);
    return () => clearTimeout(t);
  }, [state]);

  const budget = useMemo(
    () => computeLogisticsBudget(state.household, state.items),
    [state.household, state.items],
  );

  const patchHousehold = (patch: Partial<ShelterHousehold>) => {
    setState((prev) => ({
      ...prev,
      updatedAt: new Date().toISOString(),
      household: { ...prev.household, ...patch },
    }));
  };

  const handleCatSelect = (c: SupplyCategory) => {
    setNewCat(c);
    if (c === 'water') { setNewUnit('litre'); setNewCap('1'); }
    else if (c === 'food') { setNewUnit('kg'); setNewCap('3400'); }
    else if (c === 'fuel') { setNewUnit('litre'); setNewCap('1'); }
    else if (c === 'battery') { setNewUnit('adet'); setNewCap('100'); }
    else { setNewUnit('paket'); setNewCap('1'); }
  };

  const addStockItem = () => {
    if (!newName.trim()) return;
    const item: SupplyStockItem = {
      id: `sup_${Date.now().toString(36)}`,
      name: newName.trim(),
      category: newCat,
      quantity: Math.max(0, Number(newQty) || 1),
      unit: newUnit.trim() || 'adet',
      unitCapacity: Math.max(0, Number(newCap) || 1),
      expiryDate: newExp.trim() || undefined,
    };
    setState((prev) => ({
      ...prev,
      updatedAt: new Date().toISOString(),
      items: [item, ...prev.items],
    }));
    setNewName('');
    setNewExp('');
  };

  const adjustItemQty = (id: string, delta: number) => {
    setState((prev) => ({
      ...prev,
      updatedAt: new Date().toISOString(),
      items: prev.items.map((it) =>
        it.id === id ? { ...it, quantity: Math.max(0, Math.round((it.quantity + delta) * 100) / 100) } : it,
      ),
    }));
  };

  const deleteItem = (id: string) => {
    setState((prev) => ({
      ...prev,
      updatedAt: new Date().toISOString(),
      items: prev.items.filter((it) => it.id !== id),
    }));
  };

  const handleConsumeDay = () => {
    setState((prev) => ({
      ...prev,
      updatedAt: new Date().toISOString(),
      items: deductDailyRations(prev.household, prev.items, 1),
    }));
  };

  const handleResetStarter = () => {
    setState({ ...INITIAL_LOGISTICS_STATE, updatedAt: new Date().toISOString() });
  };

  const exportCsv = () => {
    const header = 'Category,Name,Quantity,Unit,UnitCapacity,TotalCapacity,Expiry\n';
    const rows = state.items
      .map((i) =>
        [
          i.category,
          `"${i.name.replace(/"/g, '""')}"`,
          i.quantity,
          `"${i.unit}"`,
          i.unitCapacity,
          Math.round(i.quantity * i.unitCapacity * 100) / 100,
          i.expiryDate || '',
        ].join(','),
      )
      .join('\n');
    const url = URL.createObjectURL(new Blob([header + rows], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = 'siginak_stok_envanteri.csv';
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  };

  const visibleItems = state.items.filter((i) => catFilter === 'all' || i.category === catFilter);

  const limitingLabel: Record<string, string> = {
    water: isEn ? 'WATER (Drinking & Cooking)' : 'SU (İçme & Pişirme)',
    food: isEn ? 'CALORIES / FOOD STOCK' : 'GIDA / KALORİ STOĞU',
    fuel: isEn ? 'HEATING / GENERATOR FUEL' : 'YAKIT / JENERATÖR & OCAK',
    battery: isEn ? 'BATTERY / OFF-GRID POWER' : 'ELEKTRİK / PİL BÜTÇESİ',
    balanced: isEn ? 'BALANCED' : 'DENGELİ',
  };

  return (
    <div className="space-y-4">
      {/* KPI Autonomy Dashboard */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div className={`rounded-xl border p-4 space-y-1 ${budget.waterDaysLeft < 3 ? 'border-[#ef4444]/60 bg-[#450a0a]/25' : 'border-[#38bdf8]/40 bg-[#0b1120]'}`}>
          <div className="flex items-center justify-between text-xs font-bold text-[#7bd0ff]">
            <span><Droplets className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Water Autonomy' : 'Su Özerkliği'}</span>
            <span className="font-mono">{budget.totalWaterL} L</span>
          </div>
          <div className="text-2xl font-extrabold text-[#f8fafc] font-mono">
            {budget.waterDaysLeft} <span className="text-xs font-normal text-[#94a3b8]">{isEn ? 'days' : 'gün'}</span>
          </div>
          <div className="text-[11px] text-[#94a3b8]">
            {isEn ? `Burn: ${budget.dailyWaterL} L/day` : `Günlük Tüketim: ${budget.dailyWaterL} L/gün`}
          </div>
        </div>

        <div className={`rounded-xl border p-4 space-y-1 ${budget.foodDaysLeft < 5 ? 'border-[#ef4444]/60 bg-[#450a0a]/25' : 'border-[#10b981]/40 bg-[#0b1120]'}`}>
          <div className="flex items-center justify-between text-xs font-bold text-[#6ee7b7]">
            <span><Package className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Food Calorie Days' : 'Gıda Kalori Bütçesi'}</span>
            <span className="font-mono">{budget.totalKcal.toLocaleString()} kcal</span>
          </div>
          <div className="text-2xl font-extrabold text-[#f8fafc] font-mono">
            {budget.foodDaysLeft} <span className="text-xs font-normal text-[#94a3b8]">{isEn ? 'days' : 'gün'}</span>
          </div>
          <div className="text-[11px] text-[#94a3b8]">
            {isEn ? `Need: ${budget.dailyKcal} kcal/day` : `Günlük İhtiyaç: ${budget.dailyKcal.toLocaleString()} kcal`}
          </div>
        </div>

        <div className="rounded-xl border border-[#f59e0b]/40 bg-[#0b1120] p-4 space-y-1">
          <div className="flex items-center justify-between text-xs font-bold text-[#fcd34d]">
            <span><Flame className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Fuel & Heating' : 'Yakıt & Jeneratör'}</span>
            <span className="font-mono">{budget.totalFuelL} L eq</span>
          </div>
          <div className="text-2xl font-extrabold text-[#f8fafc] font-mono">
            {budget.fuelDaysLeft} <span className="text-xs font-normal text-[#94a3b8]">{isEn ? 'days' : 'gün'}</span>
          </div>
          <div className="text-[11px] text-[#94a3b8]">
            {isEn ? `Burn: ${budget.dailyFuelL} L/day (Ventilate CO!)` : `Günlük: ${budget.dailyFuelL} L (Kapalı alanda CO dikkat!)`}
          </div>
        </div>

        <div className="rounded-xl border border-[#a78bfa]/40 bg-[#0b1120] p-4 space-y-1">
          <div className="flex items-center justify-between text-xs font-bold text-[#c4b5fd]">
            <span><BatteryCharging className="inline h-3.5 w-3.5 mr-1" />{isEn ? 'Battery + Solar Net' : 'Pil & Güneş Dengesi'}</span>
            <span className="font-mono">{budget.totalBatteryWh} Wh</span>
          </div>
          <div className="text-2xl font-extrabold text-[#f8fafc] font-mono">
            {budget.batteryDaysLeft === null
              ? <span className="text-[#56e5a9]">∞ (Solar+)</span>
              : <>{budget.batteryDaysLeft} <span className="text-xs font-normal text-[#94a3b8]">{isEn ? 'days' : 'gün'}</span></>}
          </div>
          <div className="text-[11px] text-[#94a3b8]">
            <Sun className="inline h-3 w-3 text-[#fbbf24] mr-0.5" />+{budget.solarDailyWh} Wh vs -{budget.dailyLoadWh} Wh/gün
          </div>
        </div>
      </div>

      {/* Bottleneck Banner & Ration Stepper */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[#334155] bg-[#111827] px-4 py-3 text-xs">
        <div className="flex items-center gap-2">
          <AlertTriangle className="h-4 w-4 text-[#f59e0b]" />
          <span className="text-[#e2e8f0]">
            <b>{isEn ? 'Limiting Bottleneck' : 'En Kritik Darboğaz'}:</b>{' '}
            <span className="font-mono text-[#fbbf24]">{limitingLabel[budget.limitingFactor]}</span> •{' '}
            {isEn ? `Core Survival Horizon: ${budget.overallSurvivalDays} days` : `Temel Hayatta Kalma Ufku: ${budget.overallSurvivalDays} gün`}
            {budget.expiringCount > 0 && (
              <span className="ml-2 rounded bg-[#ef4444]/25 px-1.5 py-0.5 text-[10px] text-[#fca5a5]">
                {budget.expiringCount} {isEn ? 'SKT <=90d' : 'SKT <=90g'}
              </span>
            )}
          </span>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={handleConsumeDay}
            className="inline-flex items-center gap-1 rounded bg-[#f59e0b] px-3 py-1.5 font-bold text-[#0b1120] hover:bg-[#fbbf24]"
          >
            <CalendarMinus className="h-3.5 w-3.5" />
            {isEn ? 'Log -1 Day Rations' : '1 Günlük Tüketimi Düş'}
          </button>
          <button
            type="button"
            onClick={exportCsv}
            className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#cbd5e1]"
          >
            <Download className="h-3.5 w-3.5" /> CSV
          </button>
          <button
            type="button"
            onClick={handleResetStarter}
            className="inline-flex items-center gap-1 rounded border border-[#334155] bg-[#0b1120] px-2.5 py-1.5 text-[#94a3b8]"
          >
            <RotateCcw className="h-3.5 w-3.5" /> {isEn ? 'Default Pack' : 'Örnek Doldur'}
          </button>
        </div>
      </div>

      {/* Main Split: Household & Energy Config + Stock Inventory */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="rounded-xl border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-4 text-xs">
          <div className="font-bold text-sm text-[#f8fafc] flex items-center gap-1.5">
            <Users className="h-4 w-4 text-[#38bdf8]" />
            {isEn ? 'Shelter Headcount & Power Profile' : 'Sığınak Kişi Sayısı & Enerji Profili'}
          </div>

          <div className="grid grid-cols-2 gap-2">
            {[
              ['adults', isEn ? 'Adults (3L/2100kcal)' : 'Yetişkin', state.household.adults],
              ['children', isEn ? 'Children (2L/1450)' : 'Çocuk', state.household.children],
              ['infants', isEn ? 'Infants (1.2L/800)' : 'Bebek', state.household.infants],
              ['pets', isEn ? 'Pets (0.5L)' : 'Evcil Hayvan', state.household.pets],
            ].map(([k, lbl, val]: any) => (
              <label key={k} className="rounded border border-[#1e293b] bg-[#0b1120] p-2 block">
                <div className="text-[10px] text-[#94a3b8]">{lbl}</div>
                <input
                  type="number"
                  min={0}
                  max={200}
                  value={val}
                  onChange={(e) => patchHousehold({ [k]: Math.max(0, Number(e.target.value) || 0) })}
                  className="mt-1 w-full bg-transparent font-mono text-sm font-bold text-[#f8fafc] outline-none"
                />
              </label>
            ))}
          </div>

          <label className="block rounded border border-[#1e293b] bg-[#0b1120] p-2">
            <div className="text-[10px] text-[#94a3b8] mb-1">
              {isEn ? 'Climate / Work Exertion Multiplier' : 'İklim / Fiziksel Efor Çarpanı'}
            </div>
            <select
              value={state.household.climateFactor}
              onChange={(e) => patchHousehold({ climateFactor: Number(e.target.value) })}
              className="w-full rounded bg-[#111827] px-2 py-1 text-[#f8fafc]"
            >
              <option value={1.0}>{isEn ? 'Normal Shelter (1.0x)' : 'Normal Sığınak (1.0x)'}</option>
              <option value={1.35}>{isEn ? 'Hot Summer / Heavy Rubble Work (1.35x Water)' : 'Sıcak Yaz / Ağır Kurtarma Eforu (1.35x Su)'}</option>
              <option value={1.15}>{isEn ? 'Winter Cold (1.15x)' : 'Kış / Soğuk (1.15x)'}</option>
            </select>
          </label>

          <div className="grid grid-cols-2 gap-2">
            <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
              <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Daily Elec Load (Wh)' : 'Günlük Yük (Wh)'}</div>
              <input
                type="number"
                value={state.household.dailyDeviceWh}
                onChange={(e) => patchHousehold({ dailyDeviceWh: Math.max(10, Number(e.target.value) || 0) })}
                className="mt-1 w-full bg-transparent font-mono text-sm font-bold text-[#f8fafc] outline-none"
              />
            </label>
            <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
              <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Solar Panel (W)' : 'Güneş Paneli (W)'}</div>
              <input
                type="number"
                value={state.household.solarPanelWatts}
                onChange={(e) => patchHousehold({ solarPanelWatts: Math.max(0, Number(e.target.value) || 0) })}
                className="mt-1 w-full bg-transparent font-mono text-sm font-bold text-[#fbbf24] outline-none"
              />
            </label>
            <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
              <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Sun Hours / Day' : 'Güneşlenme (saat)'}</div>
              <input
                type="number"
                step="0.5"
                value={state.household.sunHoursPerDay}
                onChange={(e) => patchHousehold({ sunHoursPerDay: Math.max(0, Number(e.target.value) || 0) })}
                className="mt-1 w-full bg-transparent font-mono text-sm font-bold text-[#f8fafc] outline-none"
              />
            </label>
            <label className="rounded border border-[#1e293b] bg-[#0b1120] p-2">
              <div className="text-[10px] text-[#94a3b8]">{isEn ? 'Gen Hours / Day' : 'Jeneratör (saat/gün)'}</div>
              <input
                type="number"
                step="0.5"
                value={state.household.genHoursPerDay}
                onChange={(e) => patchHousehold({ genHoursPerDay: Math.max(0, Number(e.target.value) || 0) })}
                className="mt-1 w-full bg-transparent font-mono text-sm font-bold text-[#f8fafc] outline-none"
              />
            </label>
          </div>
        </div>

        {/* Right: Inventory Table + Quick Add */}
        <div className="rounded-xl border border-[#334155] bg-[#111827] p-4 space-y-3 lg:col-span-8 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="font-bold text-sm text-[#f8fafc]">
              {isEn ? `Shelter Supply Inventory (${visibleItems.length})` : `Sığınak Erzak & Malzeme Envanteri (${visibleItems.length})`}
            </div>
            <div className="flex flex-wrap gap-1">
              {[
                ['all', isEn ? 'All' : 'Tümü'],
                ['water', isEn ? 'Water' : 'Su'],
                ['food', isEn ? 'Food' : 'Erzak'],
                ['fuel', isEn ? 'Fuel' : 'Yakıt'],
                ['battery', isEn ? 'Power' : 'Pil/Akü'],
                ['hygiene', isEn ? 'Hygiene' : 'Hijyen'],
              ].map(([id, lbl]) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setCatFilter(id as any)}
                  className={`rounded border px-2 py-0.5 text-[11px] font-semibold ${catFilter === id ? 'border-[#f59e0b] bg-[#f59e0b] text-[#0b1120]' : 'border-[#334155] bg-[#0b1120] text-[#cbd5e1]'}`}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2 sm:grid-cols-6 rounded border border-[#1e293b] bg-[#0b1120] p-2.5">
            <select value={newCat} onChange={(e) => handleCatSelect(e.target.value as SupplyCategory)} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-[#f8fafc]">
              <option value="water">{isEn ? 'Water (L)' : 'Su (L)'}</option>
              <option value="food">{isEn ? 'Food (kcal)' : 'Erzak (kcal)'}</option>
              <option value="fuel">{isEn ? 'Fuel (L eq)' : 'Yakıt (L)'}</option>
              <option value="battery">{isEn ? 'Battery (Wh)' : 'Pil/Akü (Wh)'}</option>
              <option value="hygiene">{isEn ? 'Hygiene' : 'Hijyen'}</option>
            </select>
            <input value={newName} onChange={(e) => setNewName(e.target.value)} placeholder={isEn ? 'Item name *' : 'Malzeme adı *'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-[#f8fafc] sm:col-span-2" />
            <input value={newQty} onChange={(e) => setNewQty(e.target.value)} type="number" step="0.5" placeholder={isEn ? 'Qty' : 'Adet'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[#f8fafc]" />
            <input value={newCap} onChange={(e) => setNewCap(e.target.value)} type="number" placeholder={newCat === 'food' ? 'kcal/u' : (newCat === 'battery' ? 'Wh/u' : 'L/u')} title={isEn ? 'Capacity per unit (Water=L, Food=kcal, Battery=Wh, Fuel=L)' : 'Birim başına kapasite (Su=L, Erzak=kcal, Pil=Wh, Yakıt=L)'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[#f8fafc]" />
            <button type="button" onClick={addStockItem} className="inline-flex items-center justify-center gap-1 rounded bg-[#10b981] px-2 py-1 font-bold text-[#0b1120]">
              <Plus className="h-3.5 w-3.5" /> {isEn ? 'Add' : 'Ekle'}
            </button>
            <input value={newUnit} onChange={(e) => setNewUnit(e.target.value)} placeholder={isEn ? 'Unit (kg/box)' : 'Birim (kg/kutu)'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 text-[#cbd5e1]" />
            <input value={newExp} onChange={(e) => setNewExp(e.target.value)} placeholder={isEn ? 'EXP YYYY-MM' : 'SKT YYYY-MM'} className="rounded border border-[#334155] bg-[#111827] px-2 py-1 font-mono text-[#cbd5e1]" />
          </div>

          <div className="max-h-[340px] overflow-y-auto divide-y divide-[#1e293b] rounded border border-[#1e293b] bg-[#0b1120]">
            {visibleItems.map((it) => {
              const dExp = daysUntilItemExpiry(it.expiryDate);
              const dispName = isEn ? (STARTER_ITEM_EN[it.id]?.name || it.name) : it.name;
              const dispUnit = isEn ? (STARTER_ITEM_EN[it.id]?.unit || it.unit) : it.unit;
              const capLabel =
                it.category === 'water'
                  ? `${Math.round(it.quantity * it.unitCapacity * 10) / 10} L`
                  : it.category === 'food'
                    ? `${Math.round(it.quantity * it.unitCapacity).toLocaleString()} kcal`
                    : it.category === 'fuel'
                      ? `${Math.round(it.quantity * it.unitCapacity * 10) / 10} L eq`
                      : it.category === 'battery'
                        ? `${Math.round(it.quantity * it.unitCapacity)} Wh`
                        : `${it.quantity} ${dispUnit}`;
              return (
                <div key={it.id} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                  <div className="min-w-0 flex-1">
                    <div className="font-semibold text-[#f8fafc] truncate">{dispName}</div>
                    <div className="text-[10px] text-[#94a3b8] font-mono">
                      {it.quantity} {it.unit} × {it.unitCapacity} = <span className="text-[#7bd0ff]">{capLabel}</span>
                      {it.expiryDate && (
                        <span className={`ml-2 ${dExp !== null && dExp <= 90 ? 'text-[#fca5a5] font-bold' : 'text-[#94a3b8]'}`}>
                          • SKT: {it.expiryDate}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button type="button" onClick={() => adjustItemQty(it.id, -1)} className="rounded border border-[#334155] bg-[#111827] px-2 py-0.5 font-mono text-[#e2e8f0]">-1</button>
                    <button type="button" onClick={() => adjustItemQty(it.id, 1)} className="rounded border border-[#334155] bg-[#111827] px-2 py-0.5 font-mono text-[#e2e8f0]">+1</button>
                    <button type="button" onClick={() => deleteItem(it.id)} className="p-1 text-[#94a3b8] hover:text-[#ef4444]">
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}

