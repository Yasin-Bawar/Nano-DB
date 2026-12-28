import { useEffect, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import {
  ArrowLeftRight, ArrowRight, Ban, BatteryCharging, Bike, Pencil, Plus, Printer, Receipt, ShieldCheck, Trash2, User, Wrench,
} from "lucide-react";
import {
  Badge, Button, Card, ErrorBox, Field, InfoRow, Input, PageHeader, Select, Spinner, StatusBadge, Textarea, cx,
} from "../components/ui";
import { DataTable, type Column } from "../components/DataTable";
import { ConfirmDialog, Modal } from "../components/Modal";
import { CustomerPicker, DateInput, MoneyInput, NumberInput, CardInput, type CustomerOption } from "../components/inputs";
import { MediaCapture } from "../components/MediaCapture";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";
import { useAuth } from "../context/AuthContext";
import { ATTACHMENT_KINDS, CHEMISTRY, INVOICE_STATUS } from "../lib/labels";
import { faDigits, formatDate, formatMoney, formatUsd, todayIso } from "../lib/format";
import { printNow } from "../print/PrintArea";
import { InvoicePrint } from "../print/InvoicePrint";
import { WarrantyCardsPrint } from "../print/WarrantyCard";
import { FreeServiceCell, WarrantyCell, type Invoice } from "./InvoicesPage";
import { CustomerFields, EMPTY_CUSTOMER, customerPayload } from "./CustomerFields";

export default function InvoiceDetailPage() {
  const { id = "" } = useParams();
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const [search, setSearch] = useSearchParams();
  const [data, setData] = useState<any>(null);
  const [error, setError] = useState<string | null>(null);
  const [printing, setPrinting] = useState<"invoice" | "warranty" | null>(null);
  const [editing, setEditing] = useState(false);
  const [transferOpen, setTransferOpen] = useState(false);
  const [visitOpen, setVisitOpen] = useState(false);
  const [voidOpen, setVoidOpen] = useState(false);

  const load = async () => {
    try {
      setData(await rpc<any>("invoices.get", { id }));
      setError(null);
    } catch (e: any) {
      setError(e?.message ?? "فاکتور پیدا نشد");
    }
  };
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  // `?print=1` right after saving goes straight to the printer.
  useEffect(() => {
    if (data && search.get("print") === "1") {
      search.delete("print");
      setSearch(search, { replace: true });
      setPrinting("invoice");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data]);

  useEffect(() => {
    if (!printing) return;
    printNow();
    const done = () => setPrinting(null);
    window.addEventListener("afterprint", done);
    return () => window.removeEventListener("afterprint", done);
  }, [printing]);

  if (error) return <ErrorBox message={error} />;
  if (!data) return <Spinner />;

  const inv: Invoice & Record<string, any> = data.invoice;
  const voided = inv.status === "voided";

  return (
    <div className="space-y-5">
      <PageHeader
        title={
          <>
            فاکتور <span className="ltr">{inv.invoice_no}</span>
          </>
        }
        subtitle={
          <span className="flex flex-wrap items-center gap-3">
            <StatusBadge map={INVOICE_STATUS} value={inv.status} />
            <span>تاریخ فروش: {formatDate(inv.sale_date)}</span>
            {inv.seller_name && <span>فروشنده: {inv.seller_name}</span>}
          </span>
        }
        actions={
          <>
            <Button icon={<ArrowRight className="size-4" />} onClick={() => nav("/invoices")}>
              بازگشت
            </Button>
            <Button icon={<Printer className="size-4" />} onClick={() => setPrinting("invoice")}>
              چاپ فاکتور
            </Button>
            <Button icon={<ShieldCheck className="size-4" />} onClick={() => setPrinting("warranty")}>
              چاپ کارت گرانتی باتری
            </Button>
            {!voided && can("sales.create") && (
              <>
                <Button icon={<Pencil className="size-4" />} onClick={() => setEditing(true)}>
                  ویرایش
                </Button>
                <Button icon={<ArrowLeftRight className="size-4" />} onClick={() => setTransferOpen(true)}>
                  انتقال مالکیت
                </Button>
              </>
            )}
            {!voided && can("sales.void") && (
              <Button variant="danger" icon={<Ban className="size-4" />} onClick={() => setVoidOpen(true)}>
                ابطال
              </Button>
            )}
          </>
        }
      />

      {voided && (
        <div role="alert" className="rounded-xl bg-red-50 px-4 py-3 text-sm text-red-800 ring-1 ring-red-200">
          این فاکتور باطل شده است. دلیل: {inv.void_reason}
        </div>
      )}

      <div className="flex flex-wrap gap-6 rounded-xl border border-slate-200 bg-white px-5 py-4">
        <div>
          <div className="mb-1 text-xs text-slate-500">مبلغ دریافت‌شده</div>
          <div className="text-xl font-bold text-brand-700">{formatMoney(inv.amount)}</div>
          {!!inv.amount_usd && (
            <div className="mt-0.5 text-xs text-slate-500">
              {formatUsd(inv.amount_usd)}
              {!!inv.exchange_rate && <> — نرخ {faDigits(inv.exchange_rate)}</>}
            </div>
          )}
        </div>
        <div className="border-s border-slate-200 ps-6">
          <div className="mb-1 text-xs text-slate-500">گرانتی باتری</div>
          <WarrantyCell row={inv} />
        </div>
        <div className="border-s border-slate-200 ps-6">
          <div className="mb-1 text-xs text-slate-500">آچارکشی رایگان</div>
          <FreeServiceCell row={inv} />
        </div>
      </div>

      <div className="grid gap-5 xl:grid-cols-[1fr_380px]">
        <div className="space-y-5">
          <Card title={<SectionTitle icon={<Bike className="size-4.5" />} text="موترسایکل برقی" />}>
            <div className="grid gap-x-6 sm:grid-cols-2">
              <InfoRow label="نوع و مدل">
                {inv.mc_brand} {inv.mc_model}
              </InfoRow>
              <InfoRow label="رنگ">{inv.mc_color ?? "—"}</InfoRow>
              <InfoRow label="شماره شاسی">
                <span className="ltr">{inv.mc_chassis_no}</span>
              </InfoRow>
              <InfoRow label="شماره موتور">
                <span className="ltr">{inv.mc_motor_no ?? "—"}</span>
              </InfoRow>
              <InfoRow label="قدرت موتور">{inv.mc_motor_power_w ? `${faDigits(inv.mc_motor_power_w)} وات` : "—"}</InfoRow>
              <InfoRow label="کارت NFC اول">
                {inv.nfc_uid ? <span className="ltr">{inv.nfc_uid}</span> : <span className="text-slate-400">کارت داده نشده</span>}
              </InfoRow>
              <InfoRow label="کارت NFC دوم">
                {inv.nfc_uid2 ? <span className="ltr">{inv.nfc_uid2}</span> : <span className="text-slate-400">کارت داده نشده</span>}
              </InfoRow>
              {inv.mc_notes && <InfoRow label="یادداشت">{inv.mc_notes}</InfoRow>}
            </div>
          </Card>

          <Card title={<SectionTitle icon={<BatteryCharging className="size-4.5" />} text="باتری" />}>
            <div className="grid gap-x-6 sm:grid-cols-2">
              <InfoRow label="نوع و مدل">
                {[inv.bat_brand, inv.bat_model].filter(Boolean).join(" ") || "—"}
              </InfoRow>
              <InfoRow label="شماره سریال">
                <span className="ltr">{inv.bat_serial ?? "—"}</span>
              </InfoRow>
              <InfoRow label="ترکیب">{inv.bat_chemistry ? CHEMISTRY[inv.bat_chemistry] : "—"}</InfoRow>
              <InfoRow label="مشخصات">
                {[inv.bat_voltage && `${faDigits(inv.bat_voltage)}V`, inv.bat_capacity_ah && `${faDigits(inv.bat_capacity_ah)}Ah`]
                  .filter(Boolean)
                  .join(" ") || "—"}
              </InfoRow>
              <InfoRow label="تعداد">{faDigits(inv.bat_count ?? 1)}</InfoRow>
              <InfoRow label="گرانتی">
                {inv.bat_warranty_months ? `${faDigits(inv.bat_warranty_months)} ماه — تا ${formatDate(inv.bat_warranty_end)}` : "ندارد"}
              </InfoRow>
              {inv.bat_notes && <InfoRow label="یادداشت">{inv.bat_notes}</InfoRow>}
            </div>
          </Card>

          <Card
            title={<SectionTitle icon={<Wrench className="size-4.5" />} text="سابقه آچارکشی" />}
            actions={
              !voided && can("service.edit") ? (
                <Button size="sm" icon={<Plus className="size-4" />} onClick={() => setVisitOpen(true)}>
                  ثبت مراجعه
                </Button>
              ) : null
            }
          >
            <VisitTable visits={data.visits ?? []} onChanged={load} canEdit={!voided && can("service.edit")} />
          </Card>

          <OwnerChain data={data} />
        </div>

        <div className="space-y-5">
          <CustomerPanel title="مالک فعلی" customer={data.owner} />
          {inv.is_transferred && <CustomerPanel title="خریدار اول" customer={data.buyer} muted />}
          <AttachmentPanel invoiceId={inv.id} customerId={inv.current_owner_id} rows={data.attachments ?? []} onChanged={load} />
          {inv.notes && (
            <Card title={<SectionTitle icon={<Receipt className="size-4.5" />} text="یادداشت فاکتور" />}>
              <p className="whitespace-pre-wrap text-sm text-slate-700">{inv.notes}</p>
            </Card>
          )}
        </div>
      </div>

      {printing === "invoice" && <InvoicePrint data={data} />}
      {printing === "warranty" && <WarrantyCardsPrint invoice={inv} owner={data.owner} store={data.store} />}

      <EditModal open={editing} invoice={inv} onClose={() => setEditing(false)} onSaved={() => { setEditing(false); load(); }} />
      <TransferModal
        open={transferOpen}
        invoice={inv}
        onClose={() => setTransferOpen(false)}
        onSaved={() => {
          setTransferOpen(false);
          toast.success("مالکیت انتقال یافت");
          load();
        }}
      />
      <VisitModal
        open={visitOpen}
        invoice={inv}
        onClose={() => setVisitOpen(false)}
        onSaved={() => {
          setVisitOpen(false);
          load();
        }}
      />
      <ConfirmDialog
        open={voidOpen}
        title="ابطال فاکتور"
        message="فاکتور باطل می‌شود و گرانتی و آچارکشی آن اعتبار ندارد. شماره شاسی آزاد می‌شود تا در صورت لزوم فاکتور دوباره صادر شود."
        confirmLabel="ابطال فاکتور"
        danger
        requireReason
        onClose={() => setVoidOpen(false)}
        onConfirm={async (reason) => {
          await rpc("invoices.void", { id: inv.id, reason });
          setVoidOpen(false);
          toast.success("فاکتور باطل شد");
          load();
        }}
      />
    </div>
  );
}

function SectionTitle({ icon, text }: { icon: React.ReactNode; text: string }) {
  return (
    <span className="flex items-center gap-2">
      <span className="text-brand-600">{icon}</span>
      {text}
    </span>
  );
}

/** First buyer, then every hand the motorcycle passed through. */
function OwnerChain({ data }: { data: any }) {
  const transfers: any[] = data.transfers ?? [];
  const chain = [
    { name: data.invoice.buyer_name ?? "—", date: data.invoice.sale_date, note: "خریدار اول", id: data.invoice.customer_id },
    ...transfers.map((t) => ({ name: t.to_name ?? "—", date: t.transfer_date, note: t.note ?? "انتقال مالکیت", id: t.to_customer_id })),
  ];
  return (
    <Card title={<SectionTitle icon={<ArrowLeftRight className="size-4.5" />} text="زنجیره مالکیت" />}>
      {transfers.length === 0 ? (
        <p className="text-sm text-slate-500">این موترسایکل از روز فروش دست خریدار اول است.</p>
      ) : (
        <ol className="relative space-y-4 ps-6">
          <span className="absolute inset-y-2 start-[7px] w-px bg-slate-200" aria-hidden />
          {chain.map((step, i) => (
            <li key={`${step.id}-${i}`} className="relative">
              <span
                className={cx(
                  "absolute -start-6 top-1.5 size-3.5 rounded-full ring-2 ring-white",
                  i === chain.length - 1 ? "bg-brand-600" : "bg-slate-300",
                )}
                aria-hidden
              />
              <div className="flex flex-wrap items-center gap-2">
                <span className={cx("font-medium", i === chain.length - 1 && "text-brand-700")}>{step.name}</span>
                {i === chain.length - 1 && <Badge tone="green">مالک فعلی</Badge>}
                <span className="text-xs text-slate-500">{formatDate(step.date)}</span>
              </div>
              <p className="text-xs text-slate-500">{step.note}</p>
            </li>
          ))}
        </ol>
      )}
    </Card>
  );
}

function CustomerPanel({ title, customer, muted }: { title: string; customer: any; muted?: boolean }) {
  const nav = useNavigate();
  const [photo, setPhoto] = useState<string | null>(null);
  const shot = customer?.attachments?.find((a: any) => a.kind === "customer_photo");
  useEffect(() => {
    setPhoto(null);
    if (!shot) return;
    rpc<any>("attachments.get", { id: shot.id })
      .then((full) => setPhoto(`data:${full.mime};base64,${full.data}`))
      .catch(() => {});
  }, [shot?.id]);
  if (!customer) return null;
  return (
    <Card title={<SectionTitle icon={<User className="size-4.5" />} text={title} />}>
      <div className={cx("flex gap-4", muted && "opacity-80")}>
        <div className="size-24 shrink-0 overflow-hidden rounded-lg bg-slate-100">
          {photo ? (
            <img src={photo} alt="عکس مشتری" className="h-full w-full object-cover" />
          ) : (
            <span className="grid h-full place-items-center text-[11px] text-slate-400">بدون عکس</span>
          )}
        </div>
        <div className="min-w-0 flex-1 text-sm">
          <button onClick={() => nav(`/customers/${customer.id}`)} className="font-semibold text-brand-700 hover:underline">
            {customer.full_name}
          </button>
          <div className="mt-1 space-y-0.5 text-slate-600">
            {customer.father_name && <div>ولد {customer.father_name}</div>}
            <div className="ltr">{customer.phone}</div>
            {customer.national_id && (
              <div>
                تذکره: <span className="ltr">{customer.national_id}</span>
              </div>
            )}
            {customer.province && <div>{customer.province}</div>}
            {customer.address && <div className="text-xs text-slate-500">{customer.address}</div>}
          </div>
        </div>
      </div>
    </Card>
  );
}

/** Images of the signed paper factor, plus a viewer. */
function AttachmentPanel({
  invoiceId,
  customerId,
  rows,
  onChanged,
}: {
  invoiceId: string;
  customerId: string;
  rows: any[];
  onChanged: () => void;
}) {
  const toast = useToast();
  const { can } = useAuth();
  const [open, setOpen] = useState<{ title: string; src: string } | null>(null);
  const [thumbs, setThumbs] = useState<Record<string, string>>({});

  useEffect(() => {
    rows.forEach((a) => {
      if (thumbs[a.id]) return;
      rpc<any>("attachments.get", { id: a.id })
        .then((full) => setThumbs((t) => ({ ...t, [a.id]: `data:${full.mime};base64,${full.data}` })))
        .catch(() => {});
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rows.map((a) => a.id).join(",")]);

  return (
    <Card title={<SectionTitle icon={<Receipt className="size-4.5" />} text="تصاویر فاکتور" />}>
      {rows.length > 0 && (
        <div className="mb-3 grid grid-cols-2 gap-2">
          {rows.map((a) => (
            <div key={a.id} className="relative">
              <button
                onClick={() => thumbs[a.id] && setOpen({ title: ATTACHMENT_KINDS[a.kind] ?? a.kind, src: thumbs[a.id] })}
                className="block h-24 w-full overflow-hidden rounded-lg bg-slate-100"
              >
                {thumbs[a.id] ? (
                  <img src={thumbs[a.id]} alt={ATTACHMENT_KINDS[a.kind] ?? a.kind} className="h-full w-full object-cover" />
                ) : (
                  <span className="grid h-full place-items-center text-[11px] text-slate-400">...</span>
                )}
              </button>
              {can("customers.edit") && (
                <button
                  onClick={async () => {
                    await rpc("attachments.delete", { id: a.id });
                    onChanged();
                  }}
                  title="حذف تصویر"
                  className="absolute end-1 top-1 rounded bg-white/90 p-1 text-slate-500 shadow hover:text-red-600"
                >
                  <Trash2 className="size-3.5" />
                </button>
              )}
            </div>
          ))}
        </div>
      )}
      {can("customers.edit") && (
        <MediaCapture
          label="افزودن تصویر فاکتور کاغذی"
          value={null}
          allowCamera
          hint="می‌توانید چند صفحه فاکتور را یکی‌یکی اضافه کنید"
          onChange={async (img) => {
            try {
              await rpc("attachments.put", {
                owner_entity: "invoices",
                owner_id: invoiceId,
                kind: "invoice_paper",
                mime: img.mime,
                data: img.dataUrl,
                width: img.width,
                height: img.height,
              });
              onChanged();
            } catch (e: any) {
              toast.error(e?.message ?? "ذخیره تصویر ناموفق بود");
            }
          }}
        />
      )}
      <p className="mt-2 text-xs text-slate-500">
        عکس مشتری و تذکره در پروفایل{" "}
        <a href={`#/customers/${customerId}`} className="text-brand-700 hover:underline">
          مالک فعلی
        </a>{" "}
        نگهداری می‌شود.
      </p>
      <Modal open={!!open} onClose={() => setOpen(null)} title={open?.title ?? ""} size="lg">
        {open && <img src={open.src} alt={open.title} className="mx-auto max-h-[70vh]" />}
      </Modal>
    </Card>
  );
}

function VisitTable({ visits, onChanged, canEdit }: { visits: any[]; onChanged: () => void; canEdit: boolean }) {
  const toast = useToast();
  const [removing, setRemoving] = useState<string | null>(null);
  const columns: Column<any>[] = [
    { key: "visit_date", header: "تاریخ", render: (r) => formatDate(r.visit_date), sortValue: (r) => r.visit_date, sortable: true },
    {
      key: "is_free",
      header: "نوع",
      render: (r) => (r.is_free ? <Badge tone="green">رایگان</Badge> : <Badge tone="slate">پولی</Badge>),
    },
    { key: "work_done", header: "کار انجام شده", render: (r) => r.work_done ?? "—" },
    { key: "technician", header: "تخنیکار", render: (r) => r.technician ?? "—" },
    { key: "charge", header: "هزینه", align: "end", render: (r) => (r.charge ? formatMoney(r.charge) : "—") },
    { key: "customer_name", header: "مراجعه‌کننده", render: (r) => r.customer_name ?? "—" },
  ];
  if (canEdit) {
    columns.push({
      key: "actions",
      header: "",
      render: (r) => (
        <button onClick={() => setRemoving(r.id)} title="حذف مراجعه" className="rounded p-1 text-slate-400 hover:text-red-600">
          <Trash2 className="size-4" />
        </button>
      ),
    });
  }
  return (
    <>
      <DataTable columns={columns} rows={visits} empty="تا حالا مراجعه‌ای ثبت نشده" />
      <ConfirmDialog
        open={!!removing}
        title="حذف مراجعه"
        message="این مراجعه حذف می‌شود. اگر رایگان بوده، یک مراجعه رایگان به مشتری برگردانده می‌شود."
        confirmLabel="حذف"
        danger
        onClose={() => setRemoving(null)}
        onConfirm={async () => {
          try {
            await rpc("invoices.delete_visit", { id: removing });
            setRemoving(null);
            onChanged();
          } catch (e: any) {
            toast.error(e?.message ?? "حذف ناموفق بود");
          }
        }}
      />
    </>
  );
}

const EDITABLE = [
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

function EditModal({
  open,
  invoice,
  onClose,
  onSaved,
}: {
  open: boolean;
  invoice: Record<string, any>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [f, setF] = useState<Record<string, any>>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (open) {
      setF(Object.fromEntries(EDITABLE.map((k) => [k, invoice[k] ?? ""])));
      setErr(null);
    }
  }, [open, invoice]);

  const set = (k: string, v: any) => setF((s) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const text = (key: string, label: string, ltr?: boolean) => (
    <Field label={label} error={fe(key)}>
      <Input value={f[key] ?? ""} className={ltr ? "ltr text-left uppercase" : undefined} onChange={(e) => set(key, e.target.value)} />
    </Field>
  );

  const save = async () => {
    setErr(null);
    setSaving(true);
    try {
      const row: Record<string, any> = { id: invoice.id };
      for (const k of EDITABLE) if (f[k] !== "" && f[k] !== undefined) row[k] = f[k];
      await rpc("invoices.update", { row });
      toast.success("فاکتور ویرایش شد");
      onSaved();
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "ویرایش ناموفق بود");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="ویرایش فاکتور"
      size="lg"
      footer={
        <>
          <Button variant="primary" loading={saving} onClick={save}>
            ذخیره
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <ErrorBox message={err && !err.field ? err.message : null} />
      <p className="mb-4 text-xs text-slate-500">
        تاریخ فروش و شماره فاکتور تغییر نمی‌کند. با تغییر مدت گرانتی یا آچارکشی، تاریخ ختم از همان تاریخ فروش دوباره حساب می‌شود.
      </p>
      <div className="grid gap-4 md:grid-cols-3">
        <Field label="نرخ تبادله" error={fe("exchange_rate")}>
          <NumberInput value={f.exchange_rate} min={0} max={100000} step="0.01" onChange={(v) => set("exchange_rate", v)} />
        </Field>
        <Field label="مبلغ دریافت‌شده (دالر)" error={fe("amount_usd")}>
          <NumberInput value={f.amount_usd} min={0} step="0.01" onChange={(v) => set("amount_usd", v)} />
        </Field>
        <Field label="مبلغ دریافت‌شده (افغانی)" error={fe("amount")}>
          <MoneyInput value={f.amount} onChange={(v) => set("amount", v)} />
        </Field>
        {text("mc_brand", "نوع موترسایکل")}
        {text("mc_model", "مدل")}
        {text("mc_color", "رنگ")}
        {text("mc_chassis_no", "شماره شاسی", true)}
        {text("mc_motor_no", "شماره موتور", true)}
        <Field
          label="کارت NFC اول"
          hint="در این خانه کلیک کنید و کارت را روی ریدر بگذارید. برای برداشتن کارت گم‌شده، خانه را خالی بگذارید."
          error={fe("nfc_uid")}
        >
          <CardInput value={f.nfc_uid ?? ""} onChange={(v) => set("nfc_uid", v)} placeholder="کارت را اسکن کنید" />
        </Field>
        <Field
          label="کارت NFC دوم"
          hint="هر دو کارت همین فاکتور را باز می‌کنند."
          error={fe("nfc_uid2")}
        >
          <CardInput value={f.nfc_uid2 ?? ""} onChange={(v) => set("nfc_uid2", v)} placeholder="کارت دوم را اسکن کنید" />
        </Field>
        <Field label="قدرت موتور (وات)" error={fe("mc_motor_power_w")}>
          <NumberInput value={f.mc_motor_power_w} min={0} onChange={(v) => set("mc_motor_power_w", v)} />
        </Field>
        {text("bat_brand", "نوع باتری")}
        {text("bat_model", "مدل باتری")}
        {text("bat_serial", "سریال باتری", true)}
        <Field label="ترکیب باتری" error={fe("bat_chemistry")}>
          <Select value={f.bat_chemistry ?? ""} onChange={(e) => set("bat_chemistry", e.target.value)}>
            <option value="">— انتخاب نشده —</option>
            {Object.entries(CHEMISTRY).map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="ولتاژ (V)" error={fe("bat_voltage")}>
          <NumberInput value={f.bat_voltage} min={0} max={1000} onChange={(v) => set("bat_voltage", v)} />
        </Field>
        <Field label="ظرفیت (Ah)" error={fe("bat_capacity_ah")}>
          <NumberInput value={f.bat_capacity_ah} min={0} max={1000} onChange={(v) => set("bat_capacity_ah", v)} />
        </Field>
        <Field label="تعداد باتری" error={fe("bat_count")}>
          <NumberInput value={f.bat_count} min={1} max={20} onChange={(v) => set("bat_count", v)} />
        </Field>
        <Field label="گرانتی باتری (ماه)" error={fe("bat_warranty_months")}>
          <NumberInput value={f.bat_warranty_months} min={0} max={120} onChange={(v) => set("bat_warranty_months", v)} />
        </Field>
        <Field label="آچارکشی رایگان (ماه)" error={fe("free_service_months")}>
          <NumberInput value={f.free_service_months} min={0} max={120} onChange={(v) => set("free_service_months", v)} />
        </Field>
        <Field label="تعداد مراجعه رایگان" error={fe("free_service_visits")}>
          <NumberInput value={f.free_service_visits} min={0} max={50} onChange={(v) => set("free_service_visits", v)} />
        </Field>
        <Field label="یادداشت فاکتور" error={fe("notes")} className="md:col-span-3">
          <Textarea value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} />
        </Field>
      </div>
    </Modal>
  );
}

function TransferModal({
  open,
  invoice,
  onClose,
  onSaved,
}: {
  open: boolean;
  invoice: Record<string, any>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [existing, setExisting] = useState<CustomerOption | null>(null);
  const [customer, setCustomer] = useState<Record<string, any>>({ ...EMPTY_CUSTOMER });
  const [date, setDate] = useState(todayIso());
  const [note, setNote] = useState("");
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (open) {
      setExisting(null);
      setCustomer({ ...EMPTY_CUSTOMER });
      setDate(todayIso());
      setNote("");
      setErr(null);
    }
  }, [open]);

  const fe = (k: string) => (err?.field === k ? err.message : null);
  const save = async () => {
    setErr(null);
    setSaving(true);
    try {
      const params: Record<string, unknown> = { invoice_id: invoice.id, transfer_date: date, note };
      if (existing) params.to_customer_id = existing.id;
      else params.customer = customerPayload(customer);
      await rpc("invoices.transfer", params);
      onSaved();
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "انتقال ناموفق بود");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="انتقال مالکیت موترسایکل"
      size="lg"
      footer={
        <>
          <Button variant="primary" loading={saving} onClick={save}>
            ثبت انتقال
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <ErrorBox message={err && !err.field ? err.message : null} />
      <div className="mb-4 rounded-lg bg-slate-50 px-4 py-3 text-sm text-slate-600 ring-1 ring-slate-200">
        مالک فعلی <span className="font-semibold">{invoice.owner_name}</span> است. گرانتی و آچارکشی رایگان با موترسایکل منتقل می‌شود و
        تاریخ ختم آن تغییر نمی‌کند.
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <Field label="مالک جدید (مشتری قبلی)" error={fe("to_customer_id")}>
          <CustomerPicker value={existing} onPick={setExisting} onClear={() => setExisting(null)} />
        </Field>
        <Field label="تاریخ انتقال" error={fe("transfer_date")}>
          <DateInput value={date} onChange={(v) => setDate(v ?? todayIso())} />
        </Field>
        <Field label="یادداشت انتقال" error={fe("note")} className="md:col-span-2">
          <Input value={note} placeholder="مثلاً: فروش به شخص دیگر" onChange={(e) => setNote(e.target.value)} />
        </Field>
      </div>
      {!existing && (
        <div className="mt-5 border-t border-slate-100 pt-4">
          <p className="mb-3 text-sm font-medium text-slate-700">یا معلومات مالک جدید را وارد کنید:</p>
          <CustomerFields value={customer} onChange={(k, v) => setCustomer((s) => ({ ...s, [k]: v }))} error={fe} />
        </div>
      )}
    </Modal>
  );
}

function VisitModal({
  open,
  invoice,
  onClose,
  onSaved,
}: {
  open: boolean;
  invoice: Record<string, any>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const canBeFree = invoice.free_service_state === "available";
  const [isFree, setIsFree] = useState(canBeFree);
  const [date, setDate] = useState(todayIso());
  const [work, setWork] = useState("");
  const [tech, setTech] = useState("");
  const [charge, setCharge] = useState<number | null>(0);
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (open) {
      setIsFree(canBeFree);
      setDate(todayIso());
      setWork("");
      setTech("");
      setCharge(0);
      setErr(null);
    }
  }, [open, canBeFree]);

  const save = async () => {
    setErr(null);
    setSaving(true);
    try {
      await rpc("invoices.add_visit", {
        invoice_id: invoice.id,
        visit_date: date,
        work_done: work,
        is_free: isFree,
        charge: isFree ? 0 : (charge ?? 0),
        technician: tech,
      });
      toast.success("مراجعه ثبت شد");
      onSaved();
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "ثبت مراجعه ناموفق بود");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="ثبت مراجعه آچارکشی"
      footer={
        <>
          <Button variant="primary" loading={saving} onClick={save}>
            ثبت
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <ErrorBox message={err?.message} />
      <div className="mb-4 rounded-lg bg-slate-50 px-4 py-3 text-sm ring-1 ring-slate-200">
        {canBeFree ? (
          <span className="text-emerald-700">
            {faDigits(invoice.free_remaining)} مراجعه رایگان باقی است — تا {formatDate(invoice.free_service_end)}
          </span>
        ) : (
          <span className="text-amber-700">
            آچارکشی رایگان این فاکتور تمام یا ختم شده است. فقط مراجعه پولی ثبت می‌شود.
          </span>
        )}
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <Field label="نوع مراجعه">
          <Select
            value={isFree ? "free" : "paid"}
            onChange={(e) => setIsFree(e.target.value === "free")}
            disabled={!canBeFree}
          >
            {canBeFree && <option value="free">رایگان (آچارکشی)</option>}
            <option value="paid">پولی</option>
          </Select>
        </Field>
        <Field label="تاریخ مراجعه">
          <DateInput value={date} onChange={(v) => setDate(v ?? todayIso())} />
        </Field>
        {!isFree && (
          <Field label="هزینه">
            <MoneyInput value={charge} onChange={setCharge} />
          </Field>
        )}
        <Field label="تخنیکار">
          <Input value={tech} onChange={(e) => setTech(e.target.value)} />
        </Field>
        <Field label="کار انجام شده" className="md:col-span-2">
          <Textarea value={work} placeholder="مثلاً: آچارکشی بندها، تنظیم ترمز و زنجیر" onChange={(e) => setWork(e.target.value)} />
        </Field>
      </div>
    </Modal>
  );
}
