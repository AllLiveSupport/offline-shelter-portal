export type SupplyCategory = 'water' | 'food' | 'fuel' | 'battery' | 'hygiene';

export interface SupplyStockItem {
  id: string;
  name: string;
  category: SupplyCategory;
  quantity: number;
  unit: string;
  /** Liters per unit (water), kcal per unit (food), Liters/kg per unit (fuel), Wh per unit (battery) */
  unitCapacity: number;
  expiryDate?: string;
}

export interface ShelterHousehold {
  adults: number;
  children: number;
  infants: number;
  pets: number;
  climateFactor: number; // 1.0 normal, 1.35 hot/hard work, 1.15 cold
  genFuelLPerHour: number;
  genHoursPerDay: number;
  dailyDeviceWh: number;
  solarPanelWatts: number;
  sunHoursPerDay: number;
}

export interface ShelterLogisticsState {
  version: number;
  updatedAt: string;
  household: ShelterHousehold;
  items: SupplyStockItem[];
}

export interface LogisticsSummary {
  totalWaterL: number;
  dailyWaterL: number;
  waterDaysLeft: number;
  totalKcal: number;
  dailyKcal: number;
  foodDaysLeft: number;
  totalFuelL: number;
  dailyFuelL: number;
  fuelDaysLeft: number;
  totalBatteryWh: number;
  dailyLoadWh: number;
  solarDailyWh: number;
  netBatteryDrawWh: number;
  batteryDaysLeft: number | null; // null = self-sustaining solar surplus
  overallSurvivalDays: number;
  limitingFactor: 'water' | 'food' | 'fuel' | 'battery' | 'balanced';
  expiringCount: number;
}

export const DEFAULT_HOUSEHOLD: ShelterHousehold = {
  adults: 2,
  children: 1,
  infants: 0,
  pets: 0,
  climateFactor: 1.0,
  genFuelLPerHour: 0.7,
  genHoursPerDay: 2,
  dailyDeviceWh: 220, // Laptop/Portal (60W * 2h) + LED + handheld radio charging
  solarPanelWatts: 100,
  sunHoursPerDay: 3.5,
};

export const DEFAULT_STARTER_ITEMS: SupplyStockItem[] = [
  { id: 'st_w1', name: 'Damacana İçme Suyu (19L)', category: 'water', quantity: 3, unit: 'damacana', unitCapacity: 19 },
  { id: 'st_w2', name: 'Şişe Su Koli (1.5L x 6)', category: 'water', quantity: 2, unit: 'koli', unitCapacity: 9 },
  { id: 'st_f1', name: 'Kuru Bakliyat & Bulgur (1 kg)', category: 'food', quantity: 8, unit: 'kg', unitCapacity: 3400 },
  { id: 'st_f2', name: 'Konserve Hazır Yemek & Ton (400g)', category: 'food', quantity: 10, unit: 'kutu', unitCapacity: 620 },
  { id: 'st_f3', name: 'Enerji Barı / Tahin Pekmez (500g)', category: 'food', quantity: 3, unit: 'kavanoz', unitCapacity: 2450 },
  { id: 'st_g1', name: 'Kamp LPG Tüpü (Kampanya 450g = ~0.9L eq)', category: 'fuel', quantity: 4, unit: 'kartuş', unitCapacity: 0.9 },
  { id: 'st_g2', name: 'Jeneratör Yakıtı (Benzin/Dizel Bidon)', category: 'fuel', quantity: 1, unit: 'bidon', unitCapacity: 10 },
  { id: 'st_b1', name: 'LiFePO4 Güç İstasyonu', category: 'battery', quantity: 1, unit: 'ünite', unitCapacity: 512 },
  { id: 'st_b2', name: 'Powerbank 20.000 mAh (74 Wh)', category: 'battery', quantity: 3, unit: 'adet', unitCapacity: 74 },
  { id: 'st_h1', name: 'Su Arıtma Klor Tableti / Hijyen Kiti', category: 'hygiene', quantity: 2, unit: 'paket', unitCapacity: 50 },
];

export const INITIAL_LOGISTICS_STATE: ShelterLogisticsState = {
  version: 1,
  updatedAt: new Date().toISOString(),
  household: DEFAULT_HOUSEHOLD,
  items: DEFAULT_STARTER_ITEMS,
};

export function daysUntilItemExpiry(expiryStr?: string): number | null {
  const s = (expiryStr || '').trim();
  if (!s) return null;
  let norm = s;
  if (/^\d{4}-\d{2}$/.test(s)) {
    const [y, m] = s.split('-').map(Number);
    norm = `${s}-${String(new Date(y, m, 0).getDate()).padStart(2, '0')}`;
  }
  const dt = new Date(`${norm}T23:59:59`);
  if (Number.isNaN(dt.getTime())) return null;
  return Math.ceil((dt.getTime() - Date.now()) / (24 * 3600 * 1000));
}

export function computeLogisticsBudget(
  hh: ShelterHousehold,
  items: SupplyStockItem[],
): LogisticsSummary {
  const factor = Math.max(0.7, Math.min(2.0, Number(hh.climateFactor) || 1.0));
  const dailyWaterL = Math.max(
    1.0,
    (hh.adults * 3.0 + hh.children * 2.0 + hh.infants * 1.2 + hh.pets * 0.5) * factor,
  );
  const dailyKcal = Math.max(
    500,
    (hh.adults * 2100 + hh.children * 1450 + hh.infants * 800) * (factor > 1.2 ? 1.15 : 1.0),
  );
  const dailyFuelL = Math.max(0.1, (hh.genFuelLPerHour * hh.genHoursPerDay) + 0.25); // +0.25 L/day stove eq

  let totalWaterL = 0;
  let totalKcal = 0;
  let totalFuelL = 0;
  let totalBatteryWh = 0;
  let expiringCount = 0;

  for (const it of items) {
    const q = Math.max(0, Number(it.quantity) || 0);
    const cap = Math.max(0, Number(it.unitCapacity) || 0);
    const total = q * cap;
    if (it.category === 'water') totalWaterL += total;
    else if (it.category === 'food') totalKcal += total;
    else if (it.category === 'fuel') totalFuelL += total;
    else if (it.category === 'battery') totalBatteryWh += total;

    const dExp = daysUntilItemExpiry(it.expiryDate);
    if (dExp !== null && dExp <= 90) expiringCount += 1;
  }

  const waterDaysLeft = Math.floor((totalWaterL / dailyWaterL) * 10) / 10;
  const foodDaysLeft = Math.floor((totalKcal / dailyKcal) * 10) / 10;
  const fuelDaysLeft = Math.floor((totalFuelL / dailyFuelL) * 10) / 10;

  const dailyLoadWh = Math.max(20, Number(hh.dailyDeviceWh) || 150);
  // Real-world MPPT/panel efficiency ~75%
  const solarDailyWh = Math.round((Number(hh.solarPanelWatts) || 0) * (Number(hh.sunHoursPerDay) || 0) * 0.75);
  const netBatteryDrawWh = Math.max(0, dailyLoadWh - solarDailyWh);
  const batteryDaysLeft =
    netBatteryDrawWh <= 5
      ? null
      : Math.floor((totalBatteryWh / netBatteryDrawWh) * 10) / 10;

  const overallSurvivalDays = Math.min(waterDaysLeft, foodDaysLeft);
  const candidates: { k: 'water' | 'food' | 'fuel' | 'battery'; v: number }[] = [
    { k: 'water', v: waterDaysLeft },
    { k: 'food', v: foodDaysLeft },
    { k: 'fuel', v: fuelDaysLeft },
  ];
  if (batteryDaysLeft !== null) candidates.push({ k: 'battery', v: batteryDaysLeft });
  candidates.sort((a, b) => a.v - b.v);

  return {
    totalWaterL: Math.round(totalWaterL * 10) / 10,
    dailyWaterL: Math.round(dailyWaterL * 10) / 10,
    waterDaysLeft,
    totalKcal: Math.round(totalKcal),
    dailyKcal: Math.round(dailyKcal),
    foodDaysLeft,
    totalFuelL: Math.round(totalFuelL * 10) / 10,
    dailyFuelL: Math.round(dailyFuelL * 10) / 10,
    fuelDaysLeft,
    totalBatteryWh: Math.round(totalBatteryWh),
    dailyLoadWh: Math.round(dailyLoadWh),
    solarDailyWh,
    netBatteryDrawWh: Math.round(netBatteryDrawWh),
    batteryDaysLeft,
    overallSurvivalDays,
    limitingFactor: candidates[0]?.k || 'balanced',
    expiringCount,
  };
}

export function deductDailyRations(
  hh: ShelterHousehold,
  items: SupplyStockItem[],
  daysToDeduct = 1,
): SupplyStockItem[] {
  const sum = computeLogisticsBudget(hh, items);
  const d = Math.max(0.25, daysToDeduct);
  const next = items.map((x) => ({ ...x }));

  const consumeCategory = (cat: SupplyCategory, neededAmount: number) => {
    let rem = neededAmount;
    for (const item of next) {
      if (item.category !== cat || rem <= 0 || item.quantity <= 0 || item.unitCapacity <= 0) continue;
      const availUnitsCap = item.quantity * item.unitCapacity;
      if (availUnitsCap <= rem) {
        rem -= availUnitsCap;
        item.quantity = 0;
      } else {
        const usedUnits = rem / item.unitCapacity;
        item.quantity = Math.max(0, Math.round((item.quantity - usedUnits) * 100) / 100);
        rem = 0;
      }
    }
  };

  consumeCategory('water', sum.dailyWaterL * d);
  consumeCategory('food', sum.dailyKcal * d);
  consumeCategory('fuel', sum.dailyFuelL * d);
  return next;
}

