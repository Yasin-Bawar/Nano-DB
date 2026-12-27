import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Bike, BatteryCharging, CalendarCheck, IdCard, Receipt, Save, ScanLine, User, Wrench } from "lucide-react";
import { Button, Card, ErrorBox, Field, Input, PageHeader, Select, Textarea } from "../components/ui";
import { DateInput, MoneyInput, NumberInput, CustomerPicker, CardInput, type CustomerOption } from "../components/inputs";
import { FingerprintSlot, MediaCapture, type MediaValue } from "../components/MediaCapture";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";
import { useHotkey } from "../lib/hooks";
import { CHEMISTRY } from "../lib/labels";
import { addMonthsIso, afnFromUsd, formatDate, formatMoney, formatUsd, todayIso, totalAfn, usdFromAfn } from "../lib/format";
import { useAuth } from "../context/AuthContext";
import { CustomerFields, CUSTOMER_REQUIRED, EMPTY_CUSTOMER, customerPayload } from "./CustomerFields";

/** The invoice columns the form owns. Mirrors `invoices::FIELDS`. */
const INVOICE_KEYS = [
  "sale_date",
  "amount",
  "amount_usd",
  "exchange_rate",
  "notes",
  "mc_brand",
  "mc_model",
  "mc_color",
  "mc_chassis_no",
  "mc_motor_no",
  "mc_motor_power_w",
  "nfc_uid",
  "nfc_uid2",
  "mc_notes",
  "bat_brand",
  "bat_model",
  "bat_serial",
  "bat_chemistry",
  "bat_voltage",
  "bat_capacity_ah",
  "bat_count",
  "bat_warranty_months",
  "bat_notes",
  "free_service_months",
  "free_service_visits",
] as const;

/**
 * Everything the factor must carry before it can be saved, with the label the
 * message names. Notes are free, and so is a second phone number; everything
 * else the shop wants on record.
 *
 * Checked here rather than in `validate_row` because the same columns stay
 * optional elsewhere — an ownership transfer, for instance, records a new owner
 * from a name and a phone number alone.
 */
const REQUIRED_INVOICE: Record<string, string> = {
  mc_brand: "نوع موترسایکل",
  mc_model: "مدل موترسایکل",
  mc_color: "رنگ موترسایکل",
  mc_chassis_no: "شماره شاسی",
  mc_motor_no: "شماره موتور",
  mc_motor_power_w: "قدرت موتور",
  bat_brand: "نوع باتری",
  bat_model: "مدل باتری",
  bat_serial: "شماره سریال باتری",
  bat_chemistry: "ترکیب باتری",
  bat_voltage: "ولتاژ باتری",
  bat_capacity_ah: "ظرفیت باتری",
  bat_count: "تعداد باتری",
  exchange_rate: "نرخ تبادله",
  amount_usd: "مبلغ دریافت‌شده (دالر)",
  amount: "مبلغ دریافت‌شده (افغانی)",
  free_service_months: "مدت آچارکشی رایگان",
  free_service_visits: "تعداد مراجعه رایگان",
};

/** Blank, but not zero: a warranty of zero months is a real answer. */
const missing = (v: any) => v === undefined || v === null || String(v).trim() === "";

const DEFAULTS: Record<string, any> = {
  bat_warranty_months: 12,
  bat_voltage: 60,
  bat_count: 1,
  bat_chemistry: "lithium_ion",
  free_service_months: 12,
  free_service_visits: 3,
};

/** The images collected on this screen, keyed by attachment kind. */
type Media = Record<string, MediaValue | null>;

export default function NewInvoicePage() {
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const [f, setF] = useState<Record<string, any>>({ ...DEFAULTS });
  const [customer, setCustomer] = useState<Record<string, any>>({ ...EMPTY_CUSTOMER });
  const [existing, setExisting] = useState<CustomerOption | null>(null);
  const [media, setMedia] = useState<Media>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);

  // The store decides how long the free tune-ups run and how many there are.
  useEffect(() => {
    rpc<Record<string, string>>("settings.get")
      .then((s) => {
        const months = Number(s.free_service_months);
        const visits = Number(s.free_service_visits);
        setF((prev) => ({
          ...prev,
          free_service_months: Number.isFinite(months) ? months : prev.free_service_months,
          free_service_visits: Number.isFinite(visits) ? visits : prev.free_service_visits,
        }));
      })
      .catch(() => {});
  }, []);

  const set = (k: string, v: any) => setF((s) => ({ ...s, [k]: v }));
  const setCust = (k: string, v: any) => setCustomer((s) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);

  // Today by default, but an older date can be chosen when a paper invoice
  // from before this program is being entered. Every window below is measured
  // from whatever is chosen, which is what the server does too.
  const today = todayIso();
  const saleDate = f.sale_date || today;
  const windows = useMemo(
    () => ({
      bat: Number(f.bat_warranty_months) > 0 ? addMonthsIso(saleDate, Number(f.bat_warranty_months)) : null,
      free: Number(f.free_service_months) > 0 ? addMonthsIso(saleDate, Number(f.free_service_months)) : null,
    }),
    [saleDate, f.bat_warranty_months, f.free_service_months],
  );

  // The two amounts are linked by the rate: fill one in and the other follows,
  // so the clerk can type whichever currency the customer actually paid in.
  const rate = Number(f.exchange_rate) || 0;
  const setUsd = (v: number | null) => {
    const afn = afnFromUsd(v, rate);
    setF((s) => ({ ...s, amount_usd: v, ...(afn !== null ? { amount: afn } : {}) }));
  };
  const setAfn = (v: number | null) => {
    const usd = usdFromAfn(v, rate);
    setF((s) => ({ ...s, amount: v, ...(usd !== null ? { amount_usd: usd } : {}) }));
  };
  // Shown under the dollar field so the clerk sees what it comes to in afghani.
  const afnPreview = rate > 0 && Number(f.amount_usd) > 0
    ? `${formatUsd(Number(f.amount_usd))} = ${formatMoney(afnFromUsd(Number(f.amount_usd), rate))}`
    : "اول نرخ تبادله را وارد کنید";
  const setRate = (v: number | null) => {
    setF((s) => {
      const r = Number(v) || 0;
      // Keep the dollar figure and re-derive the afghani one from the new rate.
      const afn = afnFromUsd(Number(s.amount_usd), r);
      return { ...s, exchange_rate: v, ...(afn !== null ? { amount: afn } : {}) };
    });
  };

  const useExisting = (c: CustomerOption | null) => {
    setExisting(c);
    setErr(null);
    if (!c) setCustomer({ ...EMPTY_CUSTOMER });
  };

  const save = async () => {
    setErr(null);

    // Stop at the first gap and point at the field, so the clerk is taken to
    // what is missing instead of being told the whole form is wrong.
    const gaps: [string, string][] = Object.entries(REQUIRED_INVOICE);
    if (!existing) gaps.unshift(...Object.entries(CUSTOMER_REQUIRED));
    const source = (key: string) => (key in CUSTOMER_REQUIRED && !existing ? customer : f);
    const gap = gaps.find(([key]) => missing(source(key)[key]));
    if (gap) {
      const [key, label] = gap;
      setErr(new ApiError("VALIDATION", `${label} الزامی است`, key));
      toast.error(`${label} الزامی است`);
      return;
    }

    setSaving(true);
    try {
      const row = Object.fromEntries(
        INVOICE_KEYS.filter((k) => f[k] !== undefined && f[k] !== "").map((k) => [k, f[k]]),
      );
      const params: Record<string, unknown> = { row };
      if (existing) params.customer_id = existing.id;
      else params.customer = customerPayload(customer);

      const out = await rpc<any>("invoices.create", params);
      const invoiceId = out.invoice.id as string;
      const customerId = out.invoice.customer_id as string;

      // The images could not be attached before their owners existed.
      const failed = await uploadPending(media, customerId, invoiceId);
      if (failed.length) {
        toast.error(`فاکتور ثبت شد اما ${failed.length} تصویر ذخیره نشد. از صفحه فاکتور دوباره تلاش کنید.`);
      } else {
        toast.success(`فاکتور ${out.invoice.invoice_no} ثبت شد`);
      }
      nav(`/invoices/${invoiceId}?print=1`);
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "ثبت فاکتور ناموفق بود");
    } finally {
      setSaving(false);
    }
  };

  useHotkey("F9", save, !saving);
  useHotkey("ctrl+Enter", save, !saving);

  const mc = (key: string, label: string, opts: { required?: boolean; ltr?: boolean; placeholder?: string } = {}) => (
    <Field label={label} required={opts.required} error={fe(key)}>
      <Input
        value={f[key] ?? ""}
        placeholder={opts.placeholder}
        className={opts.ltr ? "ltr text-left uppercase" : undefined}
        onChange={(e) => set(key, e.target.value)}
      />
    </Field>
  );

  return (
    <div className="mx-auto max-w-5xl space-y-5 pb-4">
      <PageHeader
        title="فاکتور جدید"
        subtitle={
          <>
            تاریخ فروش: <span className="font-medium text-slate-700">{formatDate(today)}</span> — به صورت خودکار ثبت می‌شود
          </>
        }
        actions={
          <Button variant="primary" loading={saving} icon={<Save className="size-4" />} onClick={save}>
            ثبت فاکتور <span className="ms-1 opacity-70">F9</span>
          </Button>
        }
      />

      <ErrorBox message={err && !err.field ? err.message : null} />

      {/* 1 — the buyer */}
      <Card
        title={
          <span className="flex items-center gap-2">
            <User className="size-4.5 text-brand-600" /> مشتری
          </span>
        }
      >
        <Field
          label="مشتری قبلی"
          hint={existing ? "برای وارد کردن مشتری جدید، این انتخاب را پاک کنید" : "اگر قبلاً از ما خریده، او را جستجو کنید"}
          error={fe("customer_id")}
          className="mb-4 max-w-xl"
        >
          <CustomerPicker value={existing} onPick={useExisting} onClear={() => useExisting(null)} />
        </Field>

        {existing ? (
          <ExistingCustomerCard id={existing.id} />
        ) : (
          <>
            <CustomerFields value={customer} onChange={setCust} error={fe} requireAll />
            <div className="mt-4 grid gap-3 md:grid-cols-3">
              <MediaCapture
                label="عکس مشتری"
                icon={<User className="size-4" />}
                value={media.customer_photo ?? null}
                hint="با وبکم عکس بگیرید یا فایل انتخاب کنید"
                onChange={(img) => setMedia((m) => ({ ...m, customer_photo: img }))}
                onRemove={() => setMedia((m) => ({ ...m, customer_photo: null }))}
              />
              <MediaCapture
                label="عکس تذکره"
                icon={<IdCard className="size-4" />}
                value={media.customer_id_card ?? null}
                hint="تصویر اسکن‌شده تذکره را انتخاب کنید"
                onChange={(img) => setMedia((m) => ({ ...m, customer_id_card: img }))}
                onRemove={() => setMedia((m) => ({ ...m, customer_id_card: null }))}
              />
              <FingerprintSlot />
            </div>
          </>
        )}
      </Card>

      {/* 2 — the motorcycle */}
      <Card
        title={
          <span className="flex items-center gap-2">
            <Bike className="size-4.5 text-brand-600" /> موترسایکل برقی
          </span>
        }
      >
        <div className="grid gap-4 md:grid-cols-3">
          {mc("mc_brand", "نوع", { required: true })}
          {mc("mc_model", "مدل", { required: true })}
          {mc("mc_color", "رنگ", { required: true })}
          {mc("mc_chassis_no", "شماره شاسی", { required: true, ltr: true })}
          {mc("mc_motor_no", "شماره موتور", { required: true, ltr: true })}
          <Field label="قدرت موتور (وات)" required error={fe("mc_motor_power_w")}>
            <NumberInput value={f.mc_motor_power_w} min={0} onChange={(v) => set("mc_motor_power_w", v)} />
          </Field>
          <Field
            label="کارت NFC اول"
            hint="در این خانه کلیک کنید و کارت را روی ریدر بگذارید. اختیاری است."
            error={fe("nfc_uid")}
          >
            <CardInput value={f.nfc_uid ?? ""} onChange={(v) => set("nfc_uid", v)} placeholder="کارت را اسکن کنید" />
          </Field>
          <Field
            label="کارت NFC دوم"
            hint="کارت دومی که با موترسایکل داده می‌شود. هر دو کارت همین فاکتور را باز می‌کنند."
            error={fe("nfc_uid2")}
          >
            <CardInput value={f.nfc_uid2 ?? ""} onChange={(v) => set("nfc_uid2", v)} placeholder="کارت دوم را اسکن کنید" />
          </Field>
          <Field label="یادداشت موترسایکل" error={fe("mc_notes")} className="md:col-span-3">
            <Textarea value={f.mc_notes ?? ""} onChange={(e) => set("mc_notes", e.target.value)} />
          </Field>
        </div>
      </Card>

      {/* 3 — the battery that goes with it */}
      <Card
        title={
          <span className="flex items-center gap-2">
            <BatteryCharging className="size-4.5 text-brand-600" /> باتری
          </span>
        }
      >
        <div className="grid gap-4 md:grid-cols-3">
          {mc("bat_brand", "نوع باتری", { required: true })}
          {mc("bat_model", "مدل باتری", { required: true })}
          {mc("bat_serial", "شماره سریال باتری", { required: true, ltr: true })}
          <Field label="ترکیب باتری" required error={fe("bat_chemistry")}>
            <Select value={f.bat_chemistry ?? ""} onChange={(e) => set("bat_chemistry", e.target.value)}>
              <option value="">— انتخاب نشده —</option>
              {Object.entries(CHEMISTRY).map(([v, l]) => (
                <option key={v} value={v}>
                  {l}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="ولتاژ (V)" required error={fe("bat_voltage")}>
            <NumberInput value={f.bat_voltage} min={0} max={1000} onChange={(v) => set("bat_voltage", v)} />
          </Field>
          <Field label="ظرفیت (Ah)" required error={fe("bat_capacity_ah")}>
            <NumberInput value={f.bat_capacity_ah} min={0} max={1000} onChange={(v) => set("bat_capacity_ah", v)} />
          </Field>
          <Field label="تعداد باتری" required error={fe("bat_count")}>
            <NumberInput value={f.bat_count} min={1} max={20} onChange={(v) => set("bat_count", v)} />
          </Field>
          <Field label="گرانتی باتری (ماه)" error={fe("bat_warranty_months")} hint={windows.bat ? `تا ${formatDate(windows.bat)}` : "بدون گرانتی"}>
            <NumberInput value={f.bat_warranty_months} min={0} max={120} onChange={(v) => set("bat_warranty_months", v)} />
          </Field>
          <Field label="یادداشت باتری" error={fe("bat_notes")}>
            <Input value={f.bat_notes ?? ""} onChange={(e) => set("bat_notes", e.target.value)} />
          </Field>
        </div>
      </Card>

      {/* 4 — money, free tune-ups and the paper factor */}
      <Card
        title={
          <span className="flex items-center gap-2">
            <Receipt className="size-4.5 text-brand-600" /> فاکتور
          </span>
        }
      >
        <div className="grid gap-4 md:grid-cols-3">
          <Field label="نرخ تبادله (افغانی برای ۱ دالر)" required error={fe("exchange_rate")} hint="برای تبدیل خودکار مبلغ">
            <NumberInput value={f.exchange_rate} min={0} max={100000} step="0.01" onChange={setRate} />
          </Field>
          <Field label="مبلغ دریافت‌شده (دالر)" required error={fe("amount_usd")} hint={afnPreview}>
            <NumberInput value={f.amount_usd} min={0} step="0.01" onChange={setUsd} />
          </Field>
          <Field label="مبلغ دریافت‌شده (افغانی)" required error={fe("amount")}>
            <MoneyInput value={f.amount} onChange={setAfn} invalid={!!fe("amount")} />
          </Field>
          <Field label="تاریخ فروش" error={fe("sale_date")} hint="خودکار روی امروز — برای ثبت فاکتورهای قدیمی تغییر دهید">
            <DateInput value={saleDate} onChange={(v) => set("sale_date", v || today)} />
          </Field>
          <Field label="یادداشت فاکتور" error={fe("notes")} className="md:col-span-2">
            <Input value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} />
          </Field>

          <Field
            label="آچارکشی رایگان (ماه)"
            required
            error={fe("free_service_months")}
            hint={windows.free ? `تا ${formatDate(windows.free)}` : "ندارد"}
          >
            <NumberInput value={f.free_service_months} min={0} max={120} onChange={(v) => set("free_service_months", v)} />
          </Field>
          <Field label="تعداد مراجعه رایگان" required error={fe("free_service_visits")} hint="در جریان همین مدت">
            <NumberInput value={f.free_service_visits} min={0} max={50} onChange={(v) => set("free_service_visits", v)} />
          </Field>
          <MediaCapture
            label="عکس فاکتور کاغذی"
            icon={<ScanLine className="size-4" />}
            value={media.invoice_paper ?? null}
            hint="فاکتور امضاشده را اسکن و انتخاب کنید"
            onChange={(img) => setMedia((m) => ({ ...m, invoice_paper: img }))}
            onRemove={() => setMedia((m) => ({ ...m, invoice_paper: null }))}
          />
        </div>

        <div className="mt-4 flex flex-wrap gap-3 rounded-xl bg-brand-50 px-4 py-3 text-sm text-brand-900 ring-1 ring-brand-100">
          <Badge icon={<Receipt className="size-4" />} label="مجموع" value={formatMoney(totalAfn(f.amount, f.amount_usd, rate))} />
          <Badge icon={<BatteryCharging className="size-4" />} label="گرانتی باتری" value={windows.bat ? formatDate(windows.bat) : "ندارد"} />
          <Badge
            icon={<Wrench className="size-4" />}
            label="آچارکشی رایگان"
            value={windows.free ? `${formatDate(windows.free)} · ${f.free_service_visits ?? 0} مراجعه` : "ندارد"}
          />
        </div>
      </Card>

      <div className="flex items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3">
        <p className="flex items-center gap-2 text-sm text-slate-500">
          <CalendarCheck className="size-4" />
          با ثبت فاکتور، گرانتی و آچارکشی رایگان از امروز شروع می‌شود.
        </p>
        <Button variant="primary" loading={saving} icon={<Save className="size-4" />} onClick={save} disabled={!can("sales.create")}>
          ثبت فاکتور
        </Button>
      </div>
    </div>
  );
}

function Badge({ icon, label, value }: { icon: React.ReactNode; label: string; value: string }) {
  return (
    <span className="flex items-center gap-2">
      {icon}
      <span className="text-brand-700">{label}:</span>
      <span className="font-semibold">{value}</span>
    </span>
  );
}

/** A short reminder of who was picked, so the clerk can check the photo. */
function ExistingCustomerCard({ id }: { id: string }) {
  const [data, setData] = useState<any>(null);
  const [photo, setPhoto] = useState<string | null>(null);
  useEffect(() => {
    setPhoto(null);
    rpc<any>("customers.get", { id })
      .then(async (d) => {
        setData(d);
        const shot = d.attachments?.find((a: any) => a.kind === "customer_photo");
        if (shot) {
          const full = await rpc<any>("attachments.get", { id: shot.id }).catch(() => null);
          if (full) setPhoto(`data:${full.mime};base64,${full.data}`);
        }
      })
      .catch(() => setData(null));
  }, [id]);
  if (!data) return null;
  const c = data.customer;
  return (
    <div className="flex items-center gap-4 rounded-xl bg-slate-50 p-4 ring-1 ring-slate-200">
      <div className="size-20 shrink-0 overflow-hidden rounded-lg bg-slate-200">
        {photo ? (
          <img src={photo} alt="عکس مشتری" className="h-full w-full object-cover" />
        ) : (
          <span className="grid h-full place-items-center text-[11px] text-slate-400">بدون عکس</span>
        )}
      </div>
      <div className="grid flex-1 gap-1 text-sm sm:grid-cols-2">
        <span className="font-semibold text-ink">{c.full_name}</span>
        <span className="text-slate-500">
          کد: <span className="ltr">{c.code}</span>
        </span>
        {c.father_name && <span className="text-slate-500">ولد {c.father_name}</span>}
        <span className="text-slate-500 ltr">{c.phone}</span>
        {c.national_id && (
          <span className="text-slate-500">
            تذکره: <span className="ltr">{c.national_id}</span>
          </span>
        )}
        <span className="text-slate-500">فاکتورهای قبلی: {data.invoices_as_buyer?.length ?? 0}</span>
      </div>
    </div>
  );
}

/**
 * Upload the images held on screen now that their owners have ids. Returns the
 * kinds that failed, so a partial result can be reported rather than losing the
 * invoice over a picture.
 */
async function uploadPending(media: Media, customerId: string, invoiceId: string): Promise<string[]> {
  const failed: string[] = [];
  for (const [kind, value] of Object.entries(media)) {
    if (!value?.dataUrl) continue;
    const owner = kind === "invoice_paper" ? { owner_entity: "invoices", owner_id: invoiceId } : { owner_entity: "customers", owner_id: customerId };
    try {
      await rpc("attachments.put", {
        ...owner,
        kind,
        mime: value.mime ?? "image/jpeg",
        data: value.dataUrl,
        width: value.width,
        height: value.height,
      });
    } catch {
      failed.push(kind);
    }
  }
  return failed;
}
