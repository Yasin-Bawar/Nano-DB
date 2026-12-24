import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, Plus, Printer, ScanLine, ShoppingBag, Trash2 } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatDateTime, formatMoney, formatNumber, todayIso } from "../lib/format";
import { PAYMENT_METHODS, PRICE_MODES, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { Modal } from "../components/Modal";
import {
  CustomerPicker,
  DateInput,
  MoneyInput,
  NumberInput,
  PartPicker,
  SearchInput,
  type CustomerOption,
  type PartOption,
} from "../components/inputs";
import { useToast } from "../components/Toast";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorBox,
  Field,
  InfoRow,
  Input,
  PageHeader,
  Select,
  Spinner,
  Textarea,
} from "../components/ui";
import { printNow } from "../print/PrintArea";
import SaleReceipt from "../print/SaleReceipt";

/** Parts sold over the counter. Motorcycles are invoiced in NANO Sales. */
export default function PartsSalesPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [selling, setSelling] = useState(false);
  const dq = useDebounced(q);

  const { data, loading, error, reload } = useRpc<{
    rows: any[];
    revenue: number;
    sale_count: number;
    collected: number;
    outstanding: number;
  }>("parts_sales.list", { q: dq, from: range.from, to: range.to, limit: 500 });

  return (
    <div>
      <PageHeader
        title="فروش پرزه"
        subtitle={
          data
            ? `${formatNumber(data.sale_count)} فروش · ${formatMoney(data.revenue)}` +
              (data.outstanding > 0 ? ` · ${formatMoney(data.outstanding)} نسیه` : "")
            : undefined
        }
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="شماره فروش، نام یا تلفن مشتری..." />
            {can("parts_sales.create") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setSelling(true)}>
                فروش جدید
              </Button>
            )}
          </>
        }
      />

      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/sales/${r.id}`)}
        empty="فروشی در این بازه نیست"
        columns={[
          { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
          { key: "sale_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.sale_date) },
          { key: "customer_name", header: "مشتری", render: (r) => r.customer_name ?? "مشتری نقدی" },
          {
            key: "customer_phone",
            header: "تماس",
            render: (r) => (r.customer_phone ? <span className="ltr">{r.customer_phone}</span> : "—"),
          },
          { key: "line_count", header: "اقلام", align: "end", render: (r) => faDigits(r.line_count) },
          { key: "total_qty", header: "تعداد", align: "end", render: (r) => faDigits(r.total_qty) },
          {
            key: "total",
            header: "مبلغ",
            align: "end",
            sortable: true,
            render: (r) => <span className="font-semibold">{formatMoney(r.total)}</span>,
          },
          {
            key: "owed",
            header: "نسیه",
            align: "end",
            sortable: true,
            render: (r) =>
              r.owed > 0 ? (
                <span className="num font-medium text-amber-700">{formatMoney(r.owed)}</span>
              ) : (
                <span className="text-slate-300">—</span>
              ),
          },
          {
            key: "price_mode",
            header: "قیمت",
            render: (r) =>
              r.price_mode === "wholesale" ? <Badge tone="violet">عمده</Badge> : <Badge tone="slate">پرچون</Badge>,
          },
          { key: "sold_by_name", header: "فروشنده", render: (r) => r.sold_by_name ?? "—" },
        ]}
      />

      {!loading && data?.rows.length === 0 && (
        <EmptyState icon={<ShoppingBag className="size-8" />} title="هنوز فروشی ثبت نشده">
          با «فروش جدید» پرزه را با بارکدخوان بخوانید یا از فهرست انتخاب کنید. موجودی از فروشگاه کم می‌شود.
        </EmptyState>
      )}

      <SaleForm
        open={selling}
        onClose={() => setSelling(false)}
        onSaved={(sale, overLimit) => {
          setSelling(false);
          reload();
          toast.success(`فروش ${sale.doc_no} ثبت شد`);
          if (overLimit !== null) {
            toast.error(`این مشتری حالا ${formatMoney(overLimit)} بدهکار است و از سقف قرضه گذشته است`);
          }
          navigate(`/sales/${sale.id}?print=1`);
        }}
      />
    </div>
  );
}

interface Line extends PartOption {
  qty: number;
  unit_price: number | null;
  sale_price?: number | null;
  wholesale_price?: number | null;
}

/**
 * Which of a part's two prices to offer.
 *
 * A part with no wholesale price falls back to the retail one, exactly as
 * `parts_sales.rs` does: most parts have one price, and only the ones a
 * reseller buys in quantity need the second figure typed.
 */
function priceFor(p: { sale_price?: number | null; wholesale_price?: number | null }, mode: string) {
  if (mode === "wholesale" && p.wholesale_price) return p.wholesale_price;
  return p.sale_price ?? null;
}

function SaleForm({
  open,
  onClose,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  /** `overLimit` carries what the customer now owes when it is past the credit
   *  the owner allowed — reported, not refused. */
  onSaved: (sale: { id: string; doc_no: string }, overLimit: number | null) => void;
}) {
  const [date, setDate] = useState<string | null>(todayIso());
  const [customer, setCustomer] = useState<CustomerOption | null>(null);
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [mode, setMode] = useState<"retail" | "wholesale">("retail");
  const [method, setMethod] = useState("cash");
  const [paid, setPaid] = useState<number | null>(null);
  const [discount, setDiscount] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setDate(todayIso());
    setCustomer(null);
    setName("");
    setPhone("");
    setMode("retail");
    setMethod("cash");
    setPaid(null);
    setDiscount(null);
    setNote("");
    setLines([]);
    setErr(null);
  }, [open]);

  /**
   * Scanning the same part twice adds one more of it rather than a second
   * row — which is what a clerk putting three of the same thing on the counter
   * actually does.
   */
  const add = (p: PartOption & { sale_price?: number | null; wholesale_price?: number | null }) =>
    setLines((ls) => {
      const found = ls.find((l) => l.id === p.id);
      if (found) return ls.map((l) => (l.id === p.id ? { ...l, qty: l.qty + 1 } : l));
      return [...ls, { ...p, qty: 1, unit_price: priceFor(p, mode) }];
    });
  const patch = (id: string, v: Partial<Line>) => setLines((ls) => ls.map((l) => (l.id === id ? { ...l, ...v } : l)));
  const drop = (id: string) => setLines((ls) => ls.filter((l) => l.id !== id));

  const gross = lines.reduce((s, l) => s + (l.unit_price ?? 0) * l.qty, 0);
  const total = Math.max(0, gross - (discount ?? 0));
  const owed = Math.max(0, total - (paid ?? total));

  /**
   * Switching between retail and wholesale repices the lines already on the
   * counter. Only the untouched ones: a price the clerk typed by hand was a
   * decision, and overwriting it would undo the haggling.
   */
  const changeMode = (next: "retail" | "wholesale") => {
    setMode(next);
    setLines((ls) =>
      ls.map((l) => (l.unit_price === priceFor(l, mode) ? { ...l, unit_price: priceFor(l, next) } : l)),
    );
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const res = await rpc<{
        sale: { id: string; doc_no: string };
        customer_owes: number;
        over_credit_limit: boolean;
      }>("parts_sales.create", {
        sale_date: date,
        customer_id: customer?.id ?? null,
        customer_name: name.trim() || null,
        customer_phone: phone.trim() || null,
        price_mode: mode,
        payment_method: method,
        // Left blank the core settles the sale in full (or, for «نسیه», not at
        // all), which is what a counter sale usually is.
        paid: paid,
        discount: discount ?? 0,
        note: note.trim() || null,
        lines: lines.map((l) => ({ part_id: l.id, qty: l.qty, unit_price: l.unit_price ?? null })),
      });
      onSaved(res.sale, res.over_credit_limit ? res.customer_owes : null);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} size="xl" title="فروش پرزه">
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />

        <div className="rounded-xl border border-slate-200">
          <div className="border-b border-slate-100 p-3">
            <PartPicker
              onPick={add}
              itemKind="part"
              placeholder="بارکد را بخوانید یا نام پرزه را بنویسید..."
              autoFocus
            />
            <p className="mt-2 flex items-center gap-1.5 text-xs text-slate-400">
              <ScanLine className="size-3.5" />
              خواندن دوباره یک بارکد، تعداد همان سطر را یکی زیاد می‌کند.
            </p>
          </div>
          {lines.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز پرزه‌ای اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-3 py-2 text-start font-medium">پرزه</th>
                  <th className="px-3 py-2 text-start font-medium">موجودی فروشگاه</th>
                  <th className="px-3 py-2 text-start font-medium">تعداد</th>
                  <th className="px-3 py-2 text-start font-medium">فی</th>
                  <th className="px-3 py-2 text-end font-medium">مبلغ</th>
                  <th className="w-10" />
                </tr>
              </thead>
              <tbody>
                {lines.map((l) => (
                  <tr key={l.id} className="border-t border-slate-100">
                    <td className="px-3 py-2">
                      <div className="font-medium">{l.name_fa}</div>
                      <div className="ltr text-xs text-slate-400">{l.sku ?? ""}</div>
                    </td>
                    <td className="num px-3 py-2 text-slate-500">
                      {faDigits(l.on_hand ?? 0)} {UNITS[l.unit ?? "piece"] ?? ""}
                    </td>
                    <td className="px-3 py-2">
                      <NumberInput value={l.qty} onChange={(v) => patch(l.id, { qty: v ?? 1 })} min={1} className="w-24" />
                    </td>
                    <td className="px-3 py-2">
                      <MoneyInput value={l.unit_price} onChange={(v) => patch(l.id, { unit_price: v })} />
                    </td>
                    <td className="px-3 py-2 text-end">{formatMoney((l.unit_price ?? 0) * l.qty)}</td>
                    <td className="px-3 py-2">
                      <button
                        type="button"
                        className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                        onClick={() => drop(l.id)}
                        aria-label="حذف سطر"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div className="grid gap-4 md:grid-cols-4">
          <Field label="تاریخ" required>
            <DateInput value={date} onChange={setDate} />
          </Field>
          <Field
            label="مشتری"
            hint="برای فروش نسیه الزامی است"
            className="md:col-span-2"
            error={err?.field === "customer_id" ? err.message : null}
          >
            <CustomerPicker
              value={customer}
              onPick={(c) => {
                setCustomer(c);
                // The customer's kind decides the price, which is the whole
                // point of recording it.
                const kind = c.customer_kind === "wholesale" ? "wholesale" : "retail";
                changeMode(kind);
              }}
              onClear={() => setCustomer(null)}
              invalid={err?.field === "customer_id"}
            />
          </Field>
          <Field label="نوع قیمت">
            <Select value={mode} onChange={(e) => changeMode(e.target.value as "retail" | "wholesale")}>
              {Object.entries(PRICE_MODES).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
        </div>

        {/* A walk-in has no record, so the name and phone are typed onto the
            receipt instead. Hidden once a customer is picked, because they are
            copied from the record. */}
        {!customer && (
          <div className="grid gap-4 md:grid-cols-2">
            <Field label="نام مشتری" hint="اختیاری — فقط روی رسید چاپ می‌شود">
              <Input value={name} onChange={(e) => setName(e.target.value)} />
            </Field>
            <Field label="تماس" error={err?.field === "customer_phone" ? err.message : null}>
              <Input value={phone} onChange={(e) => setPhone(e.target.value)} className="ltr text-left" />
            </Field>
          </div>
        )}

        <div className="grid gap-4 md:grid-cols-3">
          <Field label="تخفیف" error={err?.field === "discount" ? err.message : null}>
            <MoneyInput value={discount} onChange={setDiscount} />
          </Field>
          <Field label="روش پرداخت" error={err?.field === "payment_method" ? err.message : null}>
            <Select
              value={method}
              onChange={(e) => {
                setMethod(e.target.value);
                // «نسیه» means nothing was taken; anything else means it all
                // was, until the clerk says otherwise.
                setPaid(e.target.value === "credit" ? 0 : null);
              }}
            >
              {Object.entries(PAYMENT_METHODS).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field
            label="دریافتی"
            hint="خالی بماند یعنی تمام مبلغ گرفته شده"
            error={err?.field === "paid" ? err.message : null}
          >
            <MoneyInput value={paid} onChange={setPaid} />
          </Field>
        </div>

        <div className="rounded-xl bg-brand-50 px-4 py-3">
          <div className="flex items-baseline justify-between">
            <span className="text-sm text-slate-600">قابل پرداخت</span>
            <span className="text-2xl font-bold text-ink">{formatMoney(total)}</span>
          </div>
          {owed > 0 && (
            <div className="mt-2 flex items-baseline justify-between border-t border-brand-200 pt-2">
              <span className="text-sm text-amber-800">باقی‌مانده (نسیه)</span>
              <span className="num font-bold text-amber-800">{formatMoney(owed)}</span>
            </div>
          )}
          {owed > 0 && !customer && (
            <p className="mt-2 text-xs text-amber-800">
              برای فروش نسیه باید مشتری از لیست انتخاب شود، ورنه قرض به نام کسی ثبت نمی‌شود.
            </p>
          )}
        </div>

        <Field label="یادداشت">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>

        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={lines.length === 0}>
            ثبت فروش و چاپ رسید
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}

/** One sale, with the receipt. */
export function SaleDetailPage() {
  const { id = "" } = useParams();
  const { data, loading, error } = useRpc<{
    sale: any;
    lines: any[];
    settlements: any[];
    settled_later: number;
    owed: number;
  }>("parts_sales.get", { id });
  const store = useRpc<Record<string, string>>("settings.get");

  // Arriving straight from the counter: print without a second click.
  useEffect(() => {
    if (data && store.data && new URLSearchParams(window.location.hash.split("?")[1] ?? "").get("print") === "1") {
      printNow();
    }
  }, [data, store.data]);

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const { sale, lines } = data;
  const gross = lines.reduce((s, l) => s + (l.unit_price ?? 0) * (l.qty ?? 0), 0);

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            فروش <span className="ltr">{sale.doc_no}</span>
          </span>
        }
        subtitle={
          <Link to="/sales" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            فروش پرزه
          </Link>
        }
        actions={
          <Button variant="primary" icon={<Printer className="size-4" />} onClick={printNow}>
            چاپ رسید
          </Button>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="مشخصات فروش">
          <InfoRow label="تاریخ">{formatDate(sale.sale_date)}</InfoRow>
          <InfoRow label="مشتری">{sale.customer_name ?? "مشتری نقدی"}</InfoRow>
          {sale.customer_phone && (
            <InfoRow label="تماس">
              <span className="ltr">{sale.customer_phone}</span>
            </InfoRow>
          )}
          <InfoRow label="محل">{sale.location_name ?? "—"}</InfoRow>
          <InfoRow label="فروشنده">{sale.sold_by_name ?? "—"}</InfoRow>
          <InfoRow label="نوع قیمت">{PRICE_MODES[sale.price_mode ?? "retail"] ?? "پرچون"}</InfoRow>
          <InfoRow label="جمع اقلام">{formatMoney(gross)}</InfoRow>
          {(sale.discount ?? 0) > 0 && <InfoRow label="تخفیف">− {formatMoney(sale.discount)}</InfoRow>}
          <InfoRow label="قابل پرداخت">
            <span className="text-lg font-bold">{formatMoney(sale.total)}</span>
          </InfoRow>
          <InfoRow label="روش پرداخت">{PAYMENT_METHODS[sale.payment_method ?? "cash"] ?? "نقد"}</InfoRow>
          <InfoRow label="دریافت شده سر فروش">{formatMoney(sale.paid ?? 0)}</InfoRow>
          {data.settled_later > 0 && <InfoRow label="دریافت بعدی">{formatMoney(data.settled_later)}</InfoRow>}
          {data.owed > 0 && (
            <InfoRow label="باقی‌مانده">
              <span className="num font-bold text-amber-700">{formatMoney(data.owed)}</span>
            </InfoRow>
          )}
          {sale.note && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{sale.note}</p>}
          <p className="mt-3 text-xs text-slate-400">ثبت شده در {formatDateTime(sale.created_at)}</p>
        </Card>

        <Card title="اقلام" className="lg:col-span-2" padded={false}>
          <table className="w-full text-sm">
            <thead className="bg-slate-50 text-xs text-slate-500">
              <tr>
                <th className="px-4 py-2 text-start font-medium">پرزه</th>
                <th className="px-4 py-2 text-start font-medium">کود</th>
                <th className="px-4 py-2 text-end font-medium">تعداد</th>
                <th className="px-4 py-2 text-end font-medium">فی</th>
                <th className="px-4 py-2 text-end font-medium">مبلغ</th>
              </tr>
            </thead>
            <tbody>
              {lines.map((l) => (
                <tr key={l.id} className="border-t border-slate-100">
                  <td className="px-4 py-2">
                    <Link to={`/parts/${l.part_id}`} className="font-medium text-brand-700 hover:underline">
                      {l.part_name}
                    </Link>
                  </td>
                  <td className="ltr px-4 py-2 text-xs">{l.sku ?? "—"}</td>
                  <td className="num px-4 py-2 text-end">
                    {faDigits(l.qty)} <span className="text-xs text-slate-400">{UNITS[l.unit] ?? ""}</span>
                  </td>
                  <td className="px-4 py-2 text-end">{formatMoney(l.unit_price)}</td>
                  <td className="px-4 py-2 text-end font-medium">{formatMoney((l.unit_price ?? 0) * l.qty)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      </div>

      {store.data && <SaleReceipt sale={sale} lines={lines} store={store.data} owed={data.owed} />}
    </div>
  );
}
