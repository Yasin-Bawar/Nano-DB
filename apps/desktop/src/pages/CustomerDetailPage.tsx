import { useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { ArrowRight, IdCard, Pencil, Receipt, Trash2, User } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { ATTACHMENT_KINDS } from "../lib/labels";
import { Badge, Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, Tabs } from "../components/ui";
import { DataTable, type Column } from "../components/DataTable";
import { ConfirmDialog, Modal } from "../components/Modal";
import { MediaCapture, FingerprintSlot } from "../components/MediaCapture";
import { useToast } from "../components/Toast";
import { CustomerModal } from "./CustomerModal";

type Tab = "bought" | "owned" | "previous" | "visits";

export default function CustomerDetailPage() {
  const { id } = useParams();
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const { data, loading, error, reload } = useRpc<any>("customers.get", { id });
  const [tab, setTab] = useState<Tab>("bought");
  const [edit, setEdit] = useState(false);
  const [del, setDel] = useState(false);

  if (loading && !data) return <Spinner />;
  if (!data) return <ErrorBox message={error} />;
  const c = data.customer;
  const bought = data.invoices_as_buyer ?? [];
  const owned = data.invoices_as_owner ?? [];
  const previous = data.invoices_previously_owned ?? [];
  const visits = data.visits ?? [];
  const removable = bought.length === 0 && owned.length === 0 && previous.length === 0 && visits.length === 0;

  const invoiceColumns: Column<any>[] = [
    { key: "invoice_no", header: "شماره فاکتور", render: (r) => <span className="ltr">{r.invoice_no}</span> },
    { key: "sale_date", header: "تاریخ", render: (r) => formatDate(r.sale_date) },
    {
      key: "mc",
      header: "موترسایکل",
      render: (r) => (
        <div>
          <div className="font-medium">
            {r.mc_brand} {r.mc_model}
          </div>
          <div className="text-xs text-slate-500 ltr">{r.mc_chassis_no}</div>
        </div>
      ),
    },
    { key: "amount", header: "مبلغ", align: "end", render: (r) => formatMoney(r.amount) },
    {
      key: "status",
      header: "وضعیت",
      render: (r) => (r.status === "voided" ? <Badge tone="red">باطل شده</Badge> : <Badge tone="green">تکمیل شده</Badge>),
    },
  ];

  return (
    <div className="space-y-5">
      <PageHeader
        title={c.full_name}
        subtitle={
          <span className="flex flex-wrap items-center gap-3">
            <span className="ltr">{c.code}</span>
            {c.father_name && <span>ولد {c.father_name}</span>}
          </span>
        }
        actions={
          <>
            <Button icon={<ArrowRight className="size-4" />} onClick={() => navigate("/customers")}>
              بازگشت
            </Button>
            {can("customers.edit") && (
              <Button icon={<Pencil className="size-4" />} onClick={() => setEdit(true)}>
                ویرایش
              </Button>
            )}
            {can("sales.create") && (
              <Button variant="primary" icon={<Receipt className="size-4" />} onClick={() => navigate("/")}>
                فاکتور جدید
              </Button>
            )}
          </>
        }
      />

      <div className="grid gap-5 lg:grid-cols-3">
        <Card title="مشخصات">
          <InfoRow label="نام پدر">{c.father_name ?? "—"}</InfoRow>
          <InfoRow label="نام پدرکلان">{c.grandfather_name ?? "—"}</InfoRow>
          <InfoRow label="تلفن">
            <span className="ltr">{c.phone}</span>
          </InfoRow>
          <InfoRow label="تلفن دوم">
            <span className="ltr">{c.phone2 ?? "—"}</span>
          </InfoRow>
          <InfoRow label="شماره تذکره">
            <span className="ltr">{c.national_id ?? "—"}</span>
          </InfoRow>
          <InfoRow label="ولایت">{c.province ?? "—"}</InfoRow>
          <InfoRow label="آدرس">{c.address ?? "—"}</InfoRow>
          {c.notes && <p className="mt-3 whitespace-pre-line rounded-lg bg-slate-50 p-3 text-sm text-slate-600">{c.notes}</p>}
          {can("customers.edit") && removable && (
            <Button
              variant="ghost"
              size="sm"
              className="mt-3 text-red-600"
              icon={<Trash2 className="size-4" />}
              onClick={() => setDel(true)}
            >
              حذف مشتری
            </Button>
          )}
        </Card>

        <Card title="تصاویر و مدارک" className="lg:col-span-2">
          <CustomerMedia customerId={c.id} rows={data.attachments ?? []} onChanged={reload} />
        </Card>
      </div>

      <div>
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "bought", label: "خریده", count: bought.length },
            { value: "owned", label: "مالک فعلی", count: owned.length },
            { value: "previous", label: "قبلاً مالک بوده", count: previous.length },
            { value: "visits", label: "مراجعه‌ها", count: visits.length },
          ]}
        />
        {tab === "bought" && (
          <DataTable rows={bought} columns={invoiceColumns} onRowClick={(r) => navigate(`/invoices/${r.id}`)} empty="فاکتوری ندارد" />
        )}
        {tab === "owned" && (
          <DataTable
            rows={owned}
            columns={invoiceColumns}
            onRowClick={(r) => navigate(`/invoices/${r.id}`)}
            empty="موترسایکلی که به او منتقل شده باشد ثبت نشده"
          />
        )}
        {tab === "previous" && (
          <DataTable
            rows={previous}
            columns={invoiceColumns}
            onRowClick={(r) => navigate(`/invoices/${r.id}`)}
            empty="سابقه مالکیت قبلی ندارد"
          />
        )}
        {tab === "visits" && (
          <DataTable
            rows={visits}
            onRowClick={(r) => navigate(`/invoices/${r.invoice_id}`)}
            empty="مراجعه‌ای ثبت نشده"
            columns={[
              { key: "visit_date", header: "تاریخ", render: (r) => formatDate(r.visit_date) },
              { key: "invoice_no", header: "فاکتور", render: (r) => <span className="ltr">{r.invoice_no ?? "—"}</span> },
              {
                key: "is_free",
                header: "نوع",
                render: (r) => (r.is_free ? <Badge tone="green">رایگان</Badge> : <Badge tone="slate">پولی</Badge>),
              },
              { key: "charge", header: "هزینه", align: "end", render: (r) => (r.charge ? formatMoney(r.charge) : "—") },
              { key: "work_done", header: "کار انجام شده", render: (r) => r.work_done ?? "—" },
            ]}
          />
        )}
      </div>

      <CustomerModal
        open={edit}
        customer={c}
        onClose={() => setEdit(false)}
        onSaved={() => {
          setEdit(false);
          toast.success("مشخصات مشتری ذخیره شد");
          reload();
        }}
      />
      <ConfirmDialog
        open={del}
        title="حذف مشتری"
        message={`${c.full_name} حذف می‌شود. تصاویر ثبت‌شده او نیز حذف خواهد شد.`}
        confirmLabel="حذف"
        danger
        onClose={() => setDel(false)}
        onConfirm={async () => {
          try {
            await rpc("customers.delete", { id: c.id });
            toast.success("مشتری حذف شد");
            navigate("/customers");
          } catch (e: any) {
            toast.error(e?.message ?? "حذف ناموفق بود");
          }
        }}
      />
      <p className="text-xs text-slate-400">
        مجموع پرداختی این مشتری: {formatMoney(bought.reduce((s: number, r: any) => s + (r.status === "voided" ? 0 : r.amount), 0))} در{" "}
        {faDigits(bought.filter((r: any) => r.status !== "voided").length)} فاکتور
      </p>
    </div>
  );
}

/** The customer's photo and tazkira, captured at the counter. */
function CustomerMedia({ customerId, rows, onChanged }: { customerId: string; rows: any[]; onChanged: () => void }) {
  const { can } = useAuth();
  const toast = useToast();
  const [images, setImages] = useState<Record<string, string>>({});
  const [open, setOpen] = useState<{ title: string; src: string } | null>(null);

  useEffect(() => {
    rows.forEach((a) => {
      rpc<any>("attachments.get", { id: a.id })
        .then((full) => setImages((m) => ({ ...m, [a.kind]: `data:${full.mime};base64,${full.data}` })))
        .catch(() => {});
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rows.map((a) => a.id).join(",")]);

  const put = async (kind: string, img: { dataUrl: string; mime: string; width: number; height: number }) => {
    try {
      await rpc("attachments.put", {
        owner_entity: "customers",
        owner_id: customerId,
        kind,
        mime: img.mime,
        data: img.dataUrl,
        width: img.width,
        height: img.height,
      });
      onChanged();
    } catch (e: any) {
      toast.error(e?.message ?? "ذخیره تصویر ناموفق بود");
    }
  };

  const remove = async (kind: string) => {
    const row = rows.find((a) => a.kind === kind);
    if (!row) return;
    await rpc("attachments.delete", { id: row.id });
    setImages((m) => {
      const next = { ...m };
      delete next[kind];
      return next;
    });
    onChanged();
  };

  const slot = (kind: string, label: string, icon: React.ReactNode) => (
    <MediaCapture
      label={label}
      icon={icon}
      value={images[kind] ? { dataUrl: images[kind] } : null}
      disabled={!can("customers.edit")}
      disabledNote={images[kind] ? undefined : "تصویری ثبت نشده"}
      onChange={(img) => put(kind, img)}
      onRemove={() => remove(kind)}
    />
  );

  return (
    <>
      <div className="grid gap-3 md:grid-cols-3">
        {slot("customer_photo", ATTACHMENT_KINDS.customer_photo, <User className="size-4" />)}
        {slot("customer_id_card", ATTACHMENT_KINDS.customer_id_card, <IdCard className="size-4" />)}
        <FingerprintSlot />
      </div>
      {Object.keys(images).length > 0 && (
        <div className="mt-3 flex flex-wrap gap-2">
          {Object.entries(images).map(([kind, src]) => (
            <Button key={kind} size="sm" variant="ghost" onClick={() => setOpen({ title: ATTACHMENT_KINDS[kind] ?? kind, src })}>
              دیدن {ATTACHMENT_KINDS[kind] ?? kind}
            </Button>
          ))}
        </div>
      )}
      <Modal open={!!open} onClose={() => setOpen(null)} title={open?.title ?? ""} size="lg">
        {open && <img src={open.src} alt={open.title} className="mx-auto max-h-[70vh]" />}
      </Modal>
    </>
  );
}
