import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Bike, BatteryFull, Package, Plus, ShieldCheck, Trash2, UserPlus, Wrench } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { useDebounced, useHotkey } from "../lib/hooks";
import { formatMoney, formatNumber, todayIso } from "../lib/format";
import { ITEM_TYPES, PAYMENT_METHODS } from "../lib/labels";
import { CustomerPicker, DateInput, MoneyInput, NumberInput, type CustomerOption } from "../components/inputs";
import { CustomerForm } from "./CustomerForm";
import { useToast } from "../components/Toast";
import { Button, Card, ErrorBox, Field, Input, Kbd, PageHeader, Select, Textarea, cx } from "../components/ui";

interface Line {
  key: string;
  item_type: "bicycle" | "battery" | "product" | "service";
  item_id?: string;
  title: string;
  serial?: string | null;
  battery_serial?: string | null;
  stock: number;
  warranty_months: number;
  quantity: number;
  unit_price: number;
  discount: number;
}

const ICONS = { bicycle: Bike, battery: BatteryFull, product: Package, service: Wrench };

/** Item search with keyboard navigation: type, ↑/↓, Enter adds the item. */
function ItemSearch({ onPick, inputRef }: { onPick: (r: any) => void; inputRef: React.RefObject<HTMLInputElement | null> }) {
  const [q, setQ] = useState("");
  const [rows, setRows] = useState<any[]>([]);
  const [hi, setHi] = useState(0);
  const [open, setOpen] = useState(false);
  const dq = useDebounced(q, 200);
  const rowsFor = useRef("");
  useEffect(() => {
    if (!open) return;
    rpc<any[]>("items.search_sellable", { q: dq }).then((r) => { rowsFor.current = dq; setRows(r); setHi(0); }).catch(() => setRows([]));
  }, [dq, open]);
  const pick = (r: any) => { onPick(r); setQ(""); setHi(0); setOpen(false); };
  /** Enter: barcode scanners type faster than the search debounce, so search
   *  the exact text now and prefer an exact serial / code match. */
  const enter = async () => {
    const text = q.trim();
    if (!text) return;
    let list = rows;
    if (rowsFor.current !== q) {
      list = await rpc<any[]>("items.search_sellable", { q: text }).catch(() => []);
      rowsFor.current = q;
      setRows(list);
    }
    const exact = list.find((r) => (r.serial ?? "").toLowerCase() === text.toLowerCase());
    const chosen = exact ?? (rowsFor.current === q && open ? list[hi] : list[0]);
    if (chosen) pick(chosen);
  };
  return (
    <div className="relative">
      <Input ref={inputRef} value={q} placeholder="جستجوی جنس: سریال شاسی، سریال بتری، نام یا کد پرزه... (F6)"
        onFocus={() => q && setOpen(true)} onBlur={() => setTimeout(() => setOpen(false), 150)}
        onChange={(e) => { setQ(e.target.value); setOpen(e.target.value.length > 0); }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") { e.preventDefault(); if (!open) setOpen(true); else setHi((h) => Math.min(rows.length - 1, h + 1)); }
          if (e.key === "ArrowUp") { e.preventDefault(); setHi((h) => Math.max(0, h - 1)); }
          if (e.key === "Enter") { e.preventDefault(); enter(); }
          if (e.key === "Escape") setOpen(false);
        }} />
      {open && rows.length > 0 && (
        <ul className="absolute z-30 mt-1 max-h-80 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg">
          {rows.map((r, i) => {
            const Icon = ICONS[r.item_type as keyof typeof ICONS];
            return (
              <li key={r.item_type + r.item_id} onMouseDown={() => pick(r)} onMouseEnter={() => setHi(i)}
                className={cx("flex cursor-pointer items-center gap-3 px-3 py-2 text-sm", i === hi && "bg-brand-50")}>
                <Icon className="size-4 shrink-0 text-slate-400" />
                <div className="min-w-0 flex-1">
                  <div className="latin-digits font-medium">{r.title}</div>
                  <div className="text-xs text-slate-500">
                    {ITEM_TYPES[r.item_type]}{r.serial && <> — <span className="ltr">{r.serial}</span></>}
                    {r.battery_serial && <> — بتری <span className="ltr">{r.battery_serial}</span></>}
                    {r.item_type === "product" && <> — موجودی {formatNumber(r.stock)}</>}
                  </div>
                </div>
                <span className="font-semibold">{formatMoney(r.price)}</span>
              </li>
            );
          })}
        </ul>
      )}
      {open && dq && rows.length === 0 && (
        <div className="absolute z-30 mt-1 w-full rounded-lg border border-slate-200 bg-white p-3 text-sm text-slate-500 shadow-lg">جنس قابل فروش پیدا نشد.</div>
      )}
    </div>
  );
}

export default function NewSalePage() {
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const [params] = useSearchParams();
  const canPrice = can("sales.discount");
  const canPay = can("payments.create");
  const [customer, setCustomer] = useState<CustomerOption | null>(null);
  const [newCustomer, setNewCustomer] = useState(false);
  const [lines, setLines] = useState<Line[]>([]);
  const [discount, setDiscount] = useState<number | null>(0);
  const [date, setDate] = useState<string | null>(todayIso());
  const [notes, setNotes] = useState("");
  const [payAmount, setPayAmount] = useState<number | null>(null);
  const [payTouched, setPayTouched] = useState(false);
  const [method, setMethod] = useState("cash");
  const [reference, setReference] = useState("");
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const id = params.get("customer");
    if (id) rpc<any>("customers.get", { id }).then((d) => setCustomer(d.customer)).catch(() => {});
  }, [params]);

  const subtotal = useMemo(() => lines.reduce((a, l) => a + l.quantity * l.unit_price - l.discount, 0), [lines]);
  const total = Math.max(0, subtotal - (discount ?? 0));
  useEffect(() => { if (!payTouched) setPayAmount(total); }, [total, payTouched]);

  const add = (r: any) => {
    setErr(null);
    setLines((ls) => {
      const existing = ls.find((l) => l.item_type === r.item_type && l.item_id === r.item_id);
      if (existing) {
        if (r.item_type !== "product") { toast.error("این جنس قبلاً به فاکتور اضافه شده است"); return ls; }
        if (existing.quantity >= r.stock) { toast.error("موجودی کافی نیست"); return ls; }
        return ls.map((l) => (l === existing ? { ...l, quantity: l.quantity + 1 } : l));
      }
      return [...ls, { key: crypto.randomUUID(), item_type: r.item_type, item_id: r.item_id, title: r.title, serial: r.serial, battery_serial: r.battery_serial, stock: r.stock, warranty_months: r.warranty_months ?? 0, quantity: 1, unit_price: r.price ?? 0, discount: 0 }];
    });
  };
  const addService = () => setLines((ls) => [...ls, { key: crypto.randomUUID(), item_type: "service", title: "", stock: 0, warranty_months: 0, quantity: 1, unit_price: 0, discount: 0 }]);
  const update = (key: string, patch: Partial<Line>) => setLines((ls) => ls.map((l) => (l.key === key ? { ...l, ...patch } : l)));
  const remove = (key: string) => setLines((ls) => ls.filter((l) => l.key !== key));

  const save = async () => {
    if (!customer) { setErr(new ApiError("VALIDATION", "مشتری را انتخاب کنید", "customer_id")); return; }
    if (!lines.length) { setErr(new ApiError("VALIDATION", "حداقل یک جنس اضافه کنید", "items")); return; }
    if (lines.some((l) => l.item_type === "service" && !l.title.trim())) { setErr(new ApiError("VALIDATION", "شرح خدمات را بنویسید", "items")); return; }
    setBusy(true);
    setErr(null);
    try {
      const pay = canPay && (payAmount ?? 0) > 0 ? { amount: Math.min(payAmount ?? 0, total), method, reference: reference || null } : null;
      const r = await rpc<any>("sales.create", {
        customer_id: customer.id,
        sale_date: date,
        discount: discount ?? 0,
        notes: notes || null,
        payment: pay,
        items: lines.map((l) => ({ item_type: l.item_type, item_id: l.item_id ?? null, description: l.item_type === "service" ? l.title : null, quantity: l.quantity, unit_price: l.unit_price, discount: l.discount })),
      });
      toast.success(`فاکتور ${r.sale.invoice_no} ثبت شد`);
      nav(`/sales/${r.sale.id}?print=1`, { replace: true });
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  useHotkey("F6", () => searchRef.current?.focus());
  useHotkey("F9", () => { if (!busy) save(); });
  useHotkey("ctrl+Enter", () => { if (!busy) save(); });

  const warrantyCount = lines.filter((l) => (l.item_type === "bicycle" || l.item_type === "battery") && l.warranty_months > 0).length + lines.filter((l) => l.battery_serial).length;

  return (
    <div>
      <PageHeader title="فاکتور فروش جدید" subtitle={<span>جستجوی جنس <Kbd>F6</Kbd> — ثبت فاکتور <Kbd>F9</Kbd> یا <Kbd>Ctrl+Enter</Kbd></span>} />
      <div className="grid gap-4 xl:grid-cols-[1fr_340px]">
        <div className="space-y-4">
          <Card title="مشتری">
            <div className="flex gap-2">
              <div className="flex-1"><CustomerPicker value={customer} onChange={setCustomer} autoFocus={!params.get("customer")} /></div>
              {can("customers.edit") && <Button icon={<UserPlus className="size-4" />} onClick={() => setNewCustomer(true)}>مشتری جدید</Button>}
            </div>
            {err?.field === "customer_id" && <p className="mt-1 text-xs text-red-600">{err.message}</p>}
          </Card>
          <Card title="اجناس" actions={<Button size="sm" variant="ghost" icon={<Wrench className="size-4" />} onClick={addService}>افزودن خدمات</Button>}>
            <ItemSearch onPick={add} inputRef={searchRef} />
            {err?.field?.startsWith("items") && <p className="mt-1 text-xs text-red-600">{err.message}</p>}
            {lines.length === 0 ? (
              <p className="py-10 text-center text-sm text-slate-400">جنسی اضافه نشده است. سریال شاسی یا بتری را اسکن یا تایپ کنید.</p>
            ) : (
              <table className="mt-4 w-full table-fixed text-sm">
                <thead className="border-b border-slate-200 text-xs text-slate-500">
                  <tr><th className="py-2 text-start">شرح</th><th className="w-20 text-start">تعداد</th><th className="w-36 text-start">قیمت واحد</th>{canPrice && <th className="w-32 text-start">تخفیف</th>}<th className="w-28 text-end">جمع</th><th className="w-10" /></tr>
                </thead>
                <tbody>
                  {lines.map((l) => {
                    const Icon = ICONS[l.item_type];
                    return (
                      <tr key={l.key} className="border-b border-slate-100 align-top">
                        <td className="py-2 pe-2">
                          {l.item_type === "service" ? (
                            <Input value={l.title} onChange={(e) => update(l.key, { title: e.target.value })} placeholder="شرح خدمات (مثلاً نصب، ترمیم...)" autoFocus />
                          ) : (
                            <div className="flex gap-2">
                              <Icon className="mt-0.5 size-4 shrink-0 text-slate-400" />
                              <div>
                                <div className="latin-digits font-medium">{l.title}</div>
                                <div className="text-xs text-slate-500">
                                  {l.serial && <span className="ltr">{l.serial}</span>}
                                  {l.battery_serial && <> — بتری <span className="ltr">{l.battery_serial}</span></>}
                                  {l.warranty_months > 0 && <span className="ms-2 inline-flex items-center gap-1 text-brand-700"><ShieldCheck className="size-3" />{formatNumber(l.warranty_months)} ماه گرانتی</span>}
                                </div>
                              </div>
                            </div>
                          )}
                        </td>
                        <td className="py-2 pe-2">
                          {l.item_type === "product" || l.item_type === "service" ? (
                            <NumberInput value={l.quantity} min={1} max={l.item_type === "product" ? l.stock : undefined} onChange={(v) => update(l.key, { quantity: Math.max(1, Math.min(v ?? 1, l.item_type === "product" ? l.stock : 9999)) })} />
                          ) : <span className="inline-block pt-2">۱</span>}
                        </td>
                        <td className="py-2 pe-2">
                          {canPrice || l.item_type === "service" ? <MoneyInput value={l.unit_price} onChange={(v) => update(l.key, { unit_price: v ?? 0 })} /> : <span className="inline-block pt-2">{formatMoney(l.unit_price)}</span>}
                        </td>
                        {canPrice && <td className="py-2 pe-2"><MoneyInput value={l.discount} onChange={(v) => update(l.key, { discount: v ?? 0 })} /></td>}
                        <td className="py-2 pt-4 text-end font-semibold">{formatMoney(l.quantity * l.unit_price - l.discount)}</td>
                        <td className="py-2 pt-3 text-center">
                          <button className="text-slate-400 hover:text-red-600" onClick={() => remove(l.key)} aria-label="حذف"><Trash2 className="size-4" /></button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </Card>
          <Card title="یادداشت">
            <Textarea value={notes} onChange={(e) => setNotes(e.target.value)} placeholder="یادداشت روی فاکتور (اختیاری)" />
          </Card>
        </div>

        <div className="space-y-4">
          <Card title="خلاصه فاکتور">
            <div className="space-y-3 text-sm">
              <Field label="تاریخ فاکتور"><DateInput value={date} onChange={setDate} /></Field>
              <div className="flex justify-between"><span className="text-slate-500">جمع اقلام</span><span>{formatMoney(subtotal)}</span></div>
              {canPrice && <Field label="تخفیف کلی" error={err?.field === "discount" ? err.message : null}><MoneyInput value={discount} onChange={setDiscount} /></Field>}
              <div className="flex justify-between border-t border-slate-200 pt-3 text-lg font-bold"><span>مجموع</span><span className="text-brand-700">{formatMoney(total)}</span></div>
            </div>
          </Card>
          {canPay && (
            <Card title="دریافت پول">
              <div className="space-y-3">
                <Field label="مبلغ دریافتی" hint="صفر = فروش قرضه" error={err?.field === "payment.amount" ? err.message : null}>
                  <MoneyInput value={payAmount} onChange={(v) => { setPayTouched(true); setPayAmount(v); }} />
                </Field>
                <Field label="روش پرداخت">
                  <Select value={method} onChange={(e) => setMethod(e.target.value)}>
                    {Object.entries(PAYMENT_METHODS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
                  </Select>
                </Field>
                {method !== "cash" && <Field label="شماره مرجع / حواله"><Input value={reference} onChange={(e) => setReference(e.target.value)} className="ltr text-left" /></Field>}
                {total - (payAmount ?? 0) > 0 && <div className="rounded-lg bg-amber-50 p-2 text-sm text-amber-800">باقی‌مانده بر عهده مشتری: <b>{formatMoney(total - (payAmount ?? 0))}</b></div>}
              </div>
            </Card>
          )}
          {err && !["customer_id", "discount", "payment.amount"].includes(err.field ?? "") && !err.field?.startsWith("items") && <ErrorBox message={err.message} />}
          {warrantyCount > 0 && <p className="flex items-center gap-2 text-xs text-slate-500"><ShieldCheck className="size-4 text-brand-600" />{formatNumber(warrantyCount)} کارت گرانتی به صورت خودکار صادر می‌شود.</p>}
          <Button variant="primary" className="h-12 w-full text-base" loading={busy} onClick={save} icon={<Plus className="size-5" />}>ثبت فاکتور <Kbd>F9</Kbd></Button>
        </div>
      </div>
      <CustomerForm open={newCustomer} onClose={() => setNewCustomer(false)} onSaved={(c) => { setNewCustomer(false); setCustomer(c); searchRef.current?.focus(); }} />
    </div>
  );
}
