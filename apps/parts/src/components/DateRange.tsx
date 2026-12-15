import { addDaysIso, todayIso } from "../lib/format";
import { DateInput } from "./inputs";
import { Select } from "./ui";

export interface Range { from: string | null; to: string | null }

const PRESETS: { value: string; label: string; days: number | null }[] = [
  { value: "today", label: "امروز", days: 0 },
  { value: "7", label: "۷ روز اخیر", days: 6 },
  { value: "30", label: "۳۰ روز اخیر", days: 29 },
  { value: "90", label: "۳ ماه اخیر", days: 89 },
  { value: "365", label: "یک سال اخیر", days: 364 },
  { value: "all", label: "همه زمان‌ها", days: null },
];

export function presetRange(value: string): Range {
  const p = PRESETS.find((x) => x.value === value);
  if (!p || p.days === null) return { from: null, to: null };
  return { from: addDaysIso(todayIso(), -p.days), to: todayIso() };
}

/** Period picker: quick presets plus custom from/to dates (Solar Hijri). */
export function DateRangeFilter({ preset, range, onChange }: { preset: string; range: Range; onChange: (preset: string, r: Range) => void }) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Select value={preset} onChange={(e) => onChange(e.target.value, e.target.value === "custom" ? range : presetRange(e.target.value))} className="w-36">
        {PRESETS.map((p) => <option key={p.value} value={p.value}>{p.label}</option>)}
        <option value="custom">بازه دلخواه</option>
      </Select>
      {preset === "custom" && (
        <>
          <span className="text-sm text-slate-500">از</span>
          <div className="w-56"><DateInput value={range.from} onChange={(v) => onChange("custom", { ...range, from: v })} allowEmpty /></div>
          <span className="text-sm text-slate-500">تا</span>
          <div className="w-56"><DateInput value={range.to} onChange={(v) => onChange("custom", { ...range, to: v })} allowEmpty /></div>
        </>
      )}
    </div>
  );
}
