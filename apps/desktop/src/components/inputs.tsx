import { useEffect, useMemo, useRef, useState } from "react";
import { Search, X, CreditCard } from "lucide-react";
import { DARI_MONTHS, jalaliMonthLength } from "../lib/jalali";
import { enDigits, faDigits, formatNumber, isoToJalali, jalaliToIso, parseAmount, todayIso } from "../lib/format";
import { Input, Select, cx } from "./ui";
import { rpc } from "../lib/api";
import { useDebounced } from "../lib/hooks";
import { normalizeCardUid } from "../lib/card";
import { useCardReader } from "../lib/nfc";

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
      onFocus={(e) => {
        focused.current = true;
        // Quantity fields start at a sensible figure, usually 1, and a caller
        // that refuses an empty value puts it straight back. Without this a
        // clerk typing "20" over a "1" gets 120 — so the existing figure is
        // selected and the first keystroke replaces it.
        e.currentTarget.select();
      }}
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

export interface PartOption {
  id: string;
  code?: string | null;
  sku?: string | null;
  name_fa: string;
  name_en?: string | null;
  unit?: string | null;
  on_hand?: number;
  storage_location?: string | null;
}

/**
 * Pick a part by typing a few letters of its name, or by scanning it.
 *
 * A USB barcode scanner types the number and presses Enter, so Enter on an
 * exact number match selects that part straight away — the store keeper never
 * has to reach for the mouse while holding a box.
 */
export function PartPicker({
  onPick,
  placeholder = "نام قطعه، کود پرزه یا بارکد...",
  autoFocus,
  itemKind,
}: {
  onPick: (p: PartOption) => void;
  placeholder?: string;
  autoFocus?: boolean;
  /** Narrow what may be picked. The counter sells parts, never motorcycles. */
  itemKind?: "part" | "motorcycle";
}) {
  const [q, setQ] = useState("");
  const [results, setResults] = useState<PartOption[]>([]);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const dq = useDebounced(q);

  useEffect(() => {
    if (!dq.trim()) {
      setResults([]);
      return;
    }
    let live = true;
    rpc<{ rows: PartOption[] }>("parts.list", { q: dq, limit: 12, item_kind: itemKind ?? null })
      .then((r) => {
        if (live) {
          setResults(r.rows);
          setActive(0);
          setOpen(true);
        }
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [dq, itemKind]);

  const take = (p: PartOption) => {
    onPick(p);
    setQ("");
    setResults([]);
    setOpen(false);
  };

  const onKeyDown = async (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(a + 1, results.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(a - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      // A scanner's Enter arrives before the debounced search has run, so ask
      // the core for an exact match first.
      try {
        const { part } = await rpc<{ part: PartOption & { item_kind?: string } | null }>("parts.lookup", { q });
        if (part && (!itemKind || part.item_kind === itemKind)) return take(part);
      } catch {
        /* not a number: fall through to the highlighted search result */
      }
      if (results[active]) take(results[active]);
    } else if (e.key === "Escape") {
      setOpen(false);
    }
  };

  return (
    <div className="relative">
      <div className="relative">
        <Search className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
        <Input
          autoFocus={autoFocus}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={onKeyDown}
          onFocus={() => results.length && setOpen(true)}
          placeholder={placeholder}
          className="ps-9"
        />
      </div>
      {open && results.length > 0 && (
        <ul
          className="absolute z-20 mt-1 max-h-72 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg"
          onMouseDown={(e) => e.preventDefault()}
        >
          {results.map((p, i) => (
            <li key={p.id}>
              <button
                type="button"
                onMouseEnter={() => setActive(i)}
                onClick={() => take(p)}
                className={cx("flex w-full items-center gap-3 px-3 py-2 text-start text-sm", i === active && "bg-brand-50")}
              >
                <span className="min-w-0 flex-1">
                  <span className="block font-medium">{p.name_fa}</span>
                  <span className="ltr block text-xs text-slate-400">{p.sku ?? p.code ?? ""}</span>
                </span>
                <span className="num text-xs text-slate-500">موجودی {faDigits(p.on_hand ?? 0)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * The name of the shop worker collecting the parts.
 *
 * The men who come to the counter have no accounts here, so the name is typed.
 * Offering the names used before keeps one worker from becoming three
 * spellings, which would fragment the per-worker report.
 */
/**
 * Open/closed state for a suggestion list under a text field.
 *
 * The list closes a moment after the field loses focus rather than at once,
 * so that a click on a suggestion lands before the list goes away. That delay
 * has to be cancelled if the field is focused again inside it: otherwise a
 * stale timer closes a list the person has just reopened. In the shop that
 * reads as a list that will not stay open when you click back into the field;
 * in the test suite it read as a suggestion that was sometimes simply not
 * there, which is how it was found.
 */
function useSuggestions() {
  const [open, setOpen] = useState(false);
  const closing = useRef<ReturnType<typeof setTimeout> | null>(null);
  const cancel = () => {
    if (closing.current !== null) {
      clearTimeout(closing.current);
      closing.current = null;
    }
  };
  // A field unmounted while closing -- a modal shut with the list open --
  // must not leave a timer to set state on a component that has gone.
  useEffect(() => cancel, []);
  return {
    open,
    show: () => {
      cancel();
      setOpen(true);
    },
    hide: () => {
      cancel();
      setOpen(false);
    },
    hideSoon: () => {
      cancel();
      closing.current = setTimeout(() => setOpen(false), 120);
    },
  };
}

export function WorkerInput({
  value,
  onChange,
  invalid,
  autoFocus,
}: {
  value: string;
  onChange: (v: string) => void;
  invalid?: boolean;
  autoFocus?: boolean;
}) {
  const [known, setKnown] = useState<{ name: string; dispatch_count: number }[]>([]);
  const { open, show, hide, hideSoon } = useSuggestions();
  useEffect(() => {
    rpc<{ name: string; dispatch_count: number }[]>("stock.workers").then(setKnown).catch(() => {});
  }, []);
  const matches = known.filter((w) => w.name.includes(value.trim())).slice(0, 8);
  return (
    <div className="relative">
      <Input
        autoFocus={autoFocus}
        invalid={invalid}
        value={value}
        onChange={(e) => {
          onChange(e.target.value);
          show();
        }}
        onFocus={show}
        onBlur={hideSoon}
        placeholder="نام کارگری که جنس را می‌برد"
      />
      {open && matches.length > 0 && (
        <ul
          className="absolute z-20 mt-1 max-h-60 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg"
          // Picking a name must not blur the field first: the blur closes the
          // list, and the click would then land on a button that is going
          // away. Suppressing the focus change keeps the choice reliable.
          onMouseDown={(e) => e.preventDefault()}
        >
          {matches.map((w) => (
            <li key={w.name}>
              <button
                type="button"
                onClick={() => {
                  onChange(w.name);
                  hide();
                }}
                className="flex w-full items-center justify-between gap-3 px-3 py-2 text-start text-sm hover:bg-brand-50"
              >
                <span>{w.name}</span>
                <span className="num text-xs text-slate-400">{faDigits(w.dispatch_count)} بار</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export interface CustomerOption {
  id: string;
  full_name: string;
  shop_name?: string | null;
  phone?: string | null;
  customer_kind?: string | null;
  credit_limit?: number | null;
  balance?: number | null;
}

/**
 * Pick the buyer for a sale or a payment.
 *
 * Unlike the worker on a dispatch note, a customer is a record: money is owed
 * against it. So this picks an existing row and never invents one — typing a
 * name that is not on the list is not a customer, and a debt filed against a
 * typed string cannot be collected.
 */
export function CustomerPicker({
  value,
  onPick,
  onClear,
  placeholder = "نام مشتری، نام دکان یا شماره تماس...",
  autoFocus,
  invalid,
  /** Only customers who owe something — for the receipt form. */
  owingOnly,
}: {
  value: CustomerOption | null;
  onPick: (c: CustomerOption) => void;
  onClear: () => void;
  placeholder?: string;
  autoFocus?: boolean;
  invalid?: boolean;
  owingOnly?: boolean;
}) {
  const [q, setQ] = useState("");
  const [results, setResults] = useState<CustomerOption[]>([]);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const dq = useDebounced(q);

  useEffect(() => {
    if (!dq.trim()) {
      setResults([]);
      return;
    }
    let live = true;
    const call = owingOnly
      ? rpc<CustomerOption[]>("accounts.owing", { q: dq }).then((rows) => rows)
      : rpc<{ rows: CustomerOption[] }>("customers.list", { q: dq, limit: 12 }).then((r) => r.rows);
    call
      .then((rows) => {
        if (live) {
          setResults(rows);
          setActive(0);
          setOpen(true);
        }
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [dq, owingOnly]);

  const take = (c: CustomerOption) => {
    onPick(c);
    setQ("");
    setResults([]);
    setOpen(false);
  };

  if (value) {
    return (
      <div className="flex items-center justify-between gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm">
        <span className="min-w-0">
          <span className="block font-medium">{value.full_name}</span>
          <span className="block text-xs text-slate-400">
            {value.shop_name ? `${value.shop_name} — ` : ""}
            <span className="ltr">{value.phone ?? ""}</span>
          </span>
        </span>
        <button
          type="button"
          onClick={onClear}
          className="rounded p-1 text-slate-400 hover:bg-white hover:text-red-600"
          aria-label="حذف مشتری"
        >
          <X className="size-4" />
        </button>
      </div>
    );
  }

  return (
    <div className="relative">
      <div className="relative">
        <Search className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
        <Input
          autoFocus={autoFocus}
          invalid={invalid}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, results.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              if (results[active]) take(results[active]);
            } else if (e.key === "Escape") {
              setOpen(false);
            }
          }}
          onFocus={() => results.length && setOpen(true)}
          placeholder={placeholder}
          className="ps-9"
        />
      </div>
      {open && results.length > 0 && (
        <ul
          className="absolute z-20 mt-1 max-h-72 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg"
          onMouseDown={(e) => e.preventDefault()}
        >
          {results.map((c, i) => (
            <li key={c.id}>
              <button
                type="button"
                onMouseEnter={() => setActive(i)}
                onClick={() => take(c)}
                className={cx("flex w-full items-center gap-3 px-3 py-2 text-start text-sm", i === active && "bg-brand-50")}
              >
                <span className="min-w-0 flex-1">
                  <span className="block font-medium">{c.full_name}</span>
                  <span className="block text-xs text-slate-400">
                    {c.shop_name ? `${c.shop_name} — ` : ""}
                    <span className="ltr">{c.phone ?? ""}</span>
                  </span>
                </span>
                {!!c.balance && (
                  <span className="num text-xs text-amber-700">بدهی {faDigits(c.balance)}</span>
                )}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * The motorcycle models a part fits.
 *
 * Free text, because the shop thinks in model names and not in a model table —
 * but offered from the spellings already used, so «City 2000» does not become
 * three different models that no search finds together.
 */
export function ModelInput({
  value,
  onChange,
  placeholder = "مدل‌های سازگار، با کامه جدا کنید",
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
}) {
  const [known, setKnown] = useState<{ name: string; parts: number }[]>([]);
  const { open, show, hide, hideSoon } = useSuggestions();
  useEffect(() => {
    rpc<{ name: string; parts: number }[]>("parts.models", {})
      .then(setKnown)
      .catch(() => {});
  }, []);

  // Suggest against the last comma-separated piece, which is what the person is
  // typing; the ones before it are already chosen.
  const parts = value.split("،").join(",").split(",");
  const tail = (parts[parts.length - 1] ?? "").trim();
  const matches = useMemo(
    () =>
      known
        .filter((m) => tail.length > 0 && m.name.toLowerCase().includes(tail.toLowerCase()) && m.name !== tail)
        .slice(0, 8),
    [known, tail],
  );

  const append = (name: string) => {
    const head = parts.slice(0, -1).map((s) => s.trim()).filter(Boolean);
    onChange([...head, name].join("، "));
    hide();
  };

  return (
    <div className="relative">
      <Input
        value={value}
        onChange={(e) => {
          onChange(e.target.value);
          show();
        }}
        onFocus={show}
        onBlur={hideSoon}
        placeholder={placeholder}
      />
      {open && matches.length > 0 && (
        <ul
          className="absolute z-20 mt-1 max-h-60 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg"
          onMouseDown={(e) => e.preventDefault()}
        >
          {matches.map((m) => (
            <li key={m.name}>
              <button
                type="button"
                onClick={() => append(m.name)}
                className="flex w-full items-center justify-between gap-3 px-3 py-2 text-start text-sm hover:bg-brand-50"
              >
                <span>{m.name}</span>
                <span className="num text-xs text-slate-400">{faDigits(m.parts)} قطعه</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * A field a card reader can type into.
 *
 * The reader behaves as a keyboard: it types the uid and presses Enter. That
 * means no driver, no permission prompt and no device code — but it also means
 * the field must tolerate whatever spelling the firmware uses, and must not
 * submit the form when Enter arrives. Both are handled here so no caller has to
 * remember.
 */
export function CardInput({
  value,
  onChange,
  onScan,
  autoFocus,
  placeholder,
}: {
  value: string;
  onChange: (v: string) => void;
  onScan?: (v: string) => void;
  autoFocus?: boolean;
  placeholder?: string;
}) {
  // Only the box with the cursor in it takes the card.
  //
  // A motorcycle is sold with two cards, so there are two of these on the
  // factor. Without this, one tap would fill both boxes with the same number
  // -- and a reader that types instead already behaves this way, because it
  // types wherever the cursor is. Click the box you mean and tap the card;
  // both kinds of reader then do the same thing.
  const [focused, setFocused] = useState(!!autoFocus);
  useCardReader((uid) => {
    onChange(uid);
    onScan?.(uid);
  }, focused);
  return (
    <div className="relative">
      <CreditCard className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
      <Input
        value={value}
        autoFocus={autoFocus}
        placeholder={placeholder}
        className="ltr text-left uppercase ps-9"
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onChange={(e) => onChange(normalizeCardUid(e.target.value))}
        onKeyDown={(e) => {
          if (e.key !== "Enter") return;
          // A reader's Enter is the end of a uid, not a request to save the
          // factor. Without this the first card scanned would submit a
          // half-filled form.
          e.preventDefault();
          onScan?.(normalizeCardUid(e.currentTarget.value));
        }}
      />
    </div>
  );
}
