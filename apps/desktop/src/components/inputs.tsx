import { useEffect, useMemo, useRef, useState } from "react";
import { Search, X } from "lucide-react";
import { DARI_MONTHS, jalaliMonthLength } from "../lib/jalali";
import { enDigits, faDigits, formatNumber, isoToJalali, jalaliToIso, parseAmount, todayIso } from "../lib/format";
import { rpc } from "../lib/api";
import { useDebounced } from "../lib/hooks";
import { Input, Select, cx } from "./ui";

/** Search box; Ctrl+F focuses the first one on the page. */
export function SearchInput({ value, onChange, placeholder = "جستجو...", autoFocus }: { value: string; onChange: (v: string) => void; placeholder?: string; autoFocus?: boolean }) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const fn = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        ref.current?.focus();
        ref.current?.select();
      }
    };
    window.addEventListener("keydown", fn);
    return () => window.removeEventListener("keydown", fn);
  }, []);
  return (
    <div className="relative w-80">
      <Search className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
      <Input ref={ref} autoFocus={autoFocus} value={value} onChange={(e) => onChange(e.target.value)} placeholder={placeholder} className="ps-9 pe-8" data-search />
      {value && (
        <button className="absolute end-2 top-1/2 -translate-y-1/2 rounded p-1 text-slate-400 hover:text-slate-600" onClick={() => onChange("")} aria-label="پاک کردن">
          <X className="size-3.5" />
        </button>
      )}
    </div>
  );
}

/** Amount input that accepts Persian or Latin digits and shows separators. */
export function MoneyInput({ value, onChange, invalid, disabled, placeholder }: { value: number | null | undefined; onChange: (v: number | null) => void; invalid?: boolean; disabled?: boolean; placeholder?: string }) {
  const [text, setText] = useState(value === null || value === undefined ? "" : formatNumber(value));
  const focused = useRef(false);
  useEffect(() => {
    if (!focused.current) setText(value === null || value === undefined ? "" : formatNumber(value));
  }, [value]);
  return (
    <div className="relative">
      <Input
        inputMode="numeric"
        value={text}
        disabled={disabled}
        invalid={invalid}
        placeholder={placeholder}
        className="num pe-10"
        onFocus={() => (focused.current = true)}
        onBlur={() => {
          focused.current = false;
          setText(value === null || value === undefined ? "" : formatNumber(value));
        }}
        onChange={(e) => {
          const raw = e.target.value;
          setText(raw);
          const n = parseAmount(raw);
          if (raw.trim() === "") onChange(null);
          else if (n !== null && n >= 0) onChange(n);
        }}
      />
      <span className="pointer-events-none absolute end-3 top-1/2 -translate-y-1/2 text-sm text-slate-400">؋</span>
    </div>
  );
}

/**
 * Number input that lets a decimal actually be typed.
 *
 * Showing `String(value)` alone cannot work while someone is still typing:
 * after "64." the parsed number is 64, which renders as "64" and eats the
 * point the moment it is pressed — a rate like 64.5151 is unreachable. So the
 * keystrokes are kept as text while the field has focus, and the number is
 * reported alongside; leaving the field snaps the text back to the value the
 * form actually holds.
 */
export function NumberInput({ value, onChange, min, max, step, className }: { value: number | null | undefined; onChange: (v: number | null) => void; min?: number; max?: number; step?: string; className?: string }) {
  const [text, setText] = useState(value === null || value === undefined ? "" : String(value));
  const focused = useRef(false);
  useEffect(() => {
    if (!focused.current) setText(value === null || value === undefined ? "" : String(value));
  }, [value]);
  return (
    <Input
      inputMode="decimal"
      className={cx("num", className)}
      value={text}
      min={min}
      max={max}
      step={step}
      onFocus={() => (focused.current = true)}
      onBlur={() => {
        focused.current = false;
        setText(value === null || value === undefined ? "" : String(value));
      }}
      onChange={(e) => {
        const raw = enDigits(e.target.value).replace(",", ".");
        setText(raw);
        if (raw.trim() === "") return onChange(null);
        // "64." and "64.50" are valid things to be half way through typing,
        // and both parse to a usable number; anything else leaves the stored
        // value alone rather than replacing it with NaN.
        const n = Number(raw);
        if (!Number.isNaN(n)) onChange(n);
      }}
    />
  );
}

/**
 * Date input in the Afghan Solar Hijri calendar. The value is a Gregorian
 * ISO date (YYYY-MM-DD), which is what the database stores.
 */
export function DateInput({ value, onChange, allowEmpty, disabled }: { value: string | null | undefined; onChange: (iso: string | null) => void; allowEmpty?: boolean; disabled?: boolean }) {
  const parts = useMemo(() => (value ? isoToJalali(value) : null), [value]);
  const now = isoToJalali(todayIso());
  const [y, setY] = useState(parts?.jy ?? now.jy);
  const [m, setM] = useState(parts?.jm ?? now.jm);
  const [d, setD] = useState(parts?.jd ?? now.jd);
  useEffect(() => {
    if (parts) {
      setY(parts.jy);
      setM(parts.jm);
      setD(parts.jd);
    }
  }, [parts]);
  const emit = (ny: number, nm: number, nd: number) => {
    const max = jalaliMonthLength(ny, nm);
    const dd = Math.min(nd, max);
    setY(ny);
    setM(nm);
    setD(dd);
    onChange(jalaliToIso(ny, nm, dd));
  };
  if (allowEmpty && !value) {
    return (
      <button type="button" disabled={disabled} className="h-10 w-full rounded-lg border border-dashed border-slate-300 text-sm text-slate-500 hover:bg-slate-50" onClick={() => emit(now.jy, now.jm, now.jd)}>
        انتخاب تاریخ
      </button>
    );
  }
  const days = jalaliMonthLength(y, m);
  return (
    <div className="flex gap-1.5" aria-label="تاریخ">
      <Select aria-label="روز" disabled={disabled} value={d} onChange={(e) => emit(y, m, Number(e.target.value))} className="shrink-0 px-2" style={{ width: 64 }}>
        {Array.from({ length: days }, (_, i) => i + 1).map((n) => (
          <option key={n} value={n}>{faDigits(n)}</option>
        ))}
      </Select>
      <Select aria-label="ماه" disabled={disabled} value={m} onChange={(e) => emit(y, Number(e.target.value), d)} className="min-w-0 flex-1 px-2" style={{ minWidth: 84 }}>
        {DARI_MONTHS.map((name, i) => (
          <option key={name} value={i + 1}>{name}</option>
        ))}
      </Select>
      <Select aria-label="سال" disabled={disabled} value={y} onChange={(e) => emit(Number(e.target.value), m, d)} className="shrink-0 px-2" style={{ width: 80 }}>
        {Array.from({ length: 16 }, (_, i) => now.jy - 10 + i).map((n) => (
          <option key={n} value={n}>{faDigits(n)}</option>
        ))}
      </Select>
      {allowEmpty && (
        <button type="button" className="px-2 text-slate-400 hover:text-red-500" onClick={() => onChange(null)} aria-label="حذف تاریخ">
          <X className="size-4" />
        </button>
      )}
    </div>
  );
}

export interface CustomerOption {
  id: string;
  full_name: string;
  phone: string;
  code?: string;
  father_name?: string | null;
  national_id?: string | null;
}

/** Type-ahead customer search (name, phone, tazkira or code). */
export function CustomerPicker({ value, onChange, autoFocus }: { value: CustomerOption | null; onChange: (c: CustomerOption | null) => void; autoFocus?: boolean }) {
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(false);
  const [results, setResults] = useState<CustomerOption[]>([]);
  const [hi, setHi] = useState(0);
  const dq = useDebounced(q, 200);
  useEffect(() => {
    if (!open) return;
    rpc<{ rows: CustomerOption[] }>("customers.list", { q: dq, limit: 12 }).then((r) => {
      setResults(r.rows);
      setHi(0);
    }).catch(() => setResults([]));
  }, [dq, open]);
  if (value) {
    return (
      <div className="flex h-10 items-center justify-between rounded-lg border border-brand-300 bg-brand-50 px-3 text-sm">
        <span className="flex items-center gap-3">
          <span className="font-semibold">{value.full_name}</span>
          <span className="text-slate-500 ltr">{value.phone}</span>
        </span>
        <button type="button" onClick={() => onChange(null)} className="text-slate-400 hover:text-red-500" aria-label="تغییر مشتری">
          <X className="size-4" />
        </button>
      </div>
    );
  }
  return (
    <div className="relative">
      <Input
        autoFocus={autoFocus}
        value={q}
        placeholder="جستجوی مشتری قبلی: نام، شماره تماس یا شماره تذکره..."
        onFocus={() => setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 150)}
        onChange={(e) => {
          setQ(e.target.value);
          setOpen(true);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") { e.preventDefault(); setHi((h) => Math.min(results.length - 1, h + 1)); }
          if (e.key === "ArrowUp") { e.preventDefault(); setHi((h) => Math.max(0, h - 1)); }
          if (e.key === "Enter" && results[hi]) { e.preventDefault(); onChange(results[hi]); setQ(""); }
        }}
      />
      {open && results.length > 0 && (
        <ul className="absolute z-30 mt-1 max-h-72 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg">
          {results.map((c, i) => (
            <li
              key={c.id}
              onMouseDown={() => { onChange(c); setQ(""); }}
              className={cx("flex cursor-pointer justify-between px-3 py-2 text-sm", i === hi ? "bg-brand-50" : "hover:bg-slate-50")}
            >
              <span className="font-medium">
                {c.full_name}
                {c.father_name && <span className="ms-2 text-xs text-slate-400">ولد {c.father_name}</span>}
              </span>
              <span className="text-slate-500">
                <span className="ltr">{c.phone}</span>
                {c.national_id && <span className="ms-2 text-xs ltr">{c.national_id}</span>}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
