import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, Pencil, ShoppingCart, Trash2, Wallet } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { errorMessage, rpc } from "../lib/api";
import { formatDate, formatMoney } from "../lib/format";
import { ITEM_TYPES, PAYMENT_METHODS, PAYMENT_STATUS, SALE_STATUS, SERVICE_STATUS, WARRANTY_STATUS } from "../lib/labels";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge, Tabs } from "../components/ui";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { useToast } from "../components/Toast";
import { CustomerForm } from "./CustomerForm";
import { PaymentForm } from "./PaymentForm";

export default function CustomerDetailPage() {
  const { id } = useParams();
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const { data, loading, error, reload } = useRpc<any>("customers.get", { id });
  const [tab, setTab] = useState<"sales" | "payments" | "warranties" | "services">("sales");
  const [edit, setEdit] = useState(false);
  const [pay, setPay] = useState(false);
  const [del, setDel] = useState(false);
  if (loading && !data) return <Spinner />;
  if (!data) return <ErrorBox message={error} />;
  const c = data.customer;
  return (
    <div className="space-y-5">
      <PageHeader
        title={c.full_name}
        subtitle={<span className="ltr">{c.code}</span>}
        actions={<>
          <Button icon={<ArrowRight className="size-4" />} onClick={() => navigate("/customers")}>بازگشت</Button>
          {can("customers.edit") && <Button icon={<Pencil className="size-4" />} onClick={() => setEdit(true)}>ویرایش</Button>}
          {can("payments.create") && <Button icon={<Wallet className="size-4" />} onClick={() => setPay(true)}>ثبت پرداخت</Button>}
          {can("sales.create") && <Button variant="primary" icon={<ShoppingCart className="size-4" />} onClick={() => navigate(`/sales/new?customer=${c.id}`)}>فاکتور جدید</Button>}
        </>}
      />
      <div className="grid gap-5 lg:grid-cols-3">
        <Card title="مشخصات">
          <InfoRow label="نام پدر">{c.father_name ?? "—"}</InfoRow>
          <InfoRow label="تلفن"><span className="ltr">{c.phone}</span></InfoRow>
          <InfoRow label="تلفن دوم"><span className="ltr">{c.phone2 ?? "—"}</span></InfoRow>
          <InfoRow label="شماره تذکره"><span className="ltr">{c.national_id ?? "—"}</span></InfoRow>
          <InfoRow label="آدرس">{c.address ?? "—"}</InfoRow>
          {c.notes && <p className="mt-3 whitespace-pre-line rounded-lg bg-slate-50 p-3 text-sm text-slate-600">{c.notes}</p>}
          {can("customers.edit") && data.sales.length === 0 && data.payments.length === 0 && (
            <Button variant="ghost" size="sm" className="mt-3 text-red-600" icon={<Trash2 className="size-4" />} onClick={() => setDel(true)}>حذف مشتری</Button>
          )}
        </Card>
        <Card title="وضعیت حساب" className="lg:col-span-2">
          <div className="grid grid-cols-3 gap-4 text-center">
            <div className="rounded-xl bg-slate-50 p-4"><div className="text-sm text-slate-500">مجموع خرید</div><div className="mt-1 text-xl font-bold num">{formatMoney(c.total_sales)}</div></div>
            <div className="rounded-xl bg-emerald-50 p-4"><div className="text-sm text-emerald-700">پرداخت شده</div><div className="mt-1 text-xl font-bold text-emerald-700 num">{formatMoney(c.total_paid)}</div></div>
            <div className={`rounded-xl p-4 ${c.balance > 0 ? "bg-red-50" : "bg-slate-50"}`}><div className="text-sm text-slate-500">باقی‌داری</div><div className={`mt-1 text-xl font-bold num ${c.balance > 0 ? "text-red-600" : ""}`}>{formatMoney(c.balance)}</div></div>
          </div>
        </Card>
      </div>
      <div>
        <Tabs value={tab} onChange={setTab} tabs={[
          { value: "sales", label: "فاکتورها", count: data.sales.length },
          { value: "payments", label: "پرداخت‌ها", count: data.payments.length },
          { value: "warranties", label: "گرانتی‌ها", count: data.warranties.length },
          { value: "services", label: "ترمیم‌ها", count: data.services.length },
        ]} />
        {tab === "sales" && <DataTable rows={data.sales} onRowClick={(r) => navigate(`/sales/${r.id}`)} columns={[
          { key: "invoice_no", header: "شماره فاکتور", render: (r) => <span className="ltr">{r.invoice_no}</span> },
          { key: "sale_date", header: "تاریخ", render: (r) => formatDate(r.sale_date) },
          { key: "total", header: "مجموع", align: "end", render: (r) => formatMoney(r.total) },
          { key: "paid", header: "پرداخت شده", align: "end", render: (r) => formatMoney(r.paid) },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={SALE_STATUS} value={r.status} /> },
        ]} />}
        {tab === "payments" && <DataTable rows={data.payments} columns={[
          { key: "receipt_no", header: "شماره رسید", render: (r) => <span className="ltr">{r.receipt_no}</span> },
          { key: "payment_date", header: "تاریخ", render: (r) => formatDate(r.payment_date) },
          { key: "method", header: "روش", render: (r) => PAYMENT_METHODS[r.method] ?? r.method },
          { key: "invoice_no", header: "فاکتور", render: (r) => <span className="ltr">{r.invoice_no ?? "—"}</span> },
          { key: "amount", header: "مبلغ", align: "end", render: (r) => formatMoney(r.amount) },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={PAYMENT_STATUS} value={r.status} /> },
        ]} />}
        {tab === "warranties" && <DataTable rows={data.warranties} onRowClick={(r) => navigate(`/warranties/${r.id}`)} columns={[
          { key: "warranty_no", header: "شماره", render: (r) => <span className="ltr">{r.warranty_no}</span> },
          { key: "item_type", header: "نوع", render: (r) => ITEM_TYPES[r.item_type] },
          { key: "serial", header: "سریال", render: (r) => <span className="ltr">{r.serial}</span> },
          { key: "end_date", header: "اعتبار تا", render: (r) => formatDate(r.end_date) },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={WARRANTY_STATUS} value={r.status} /> },
        ]} />}
        {tab === "services" && <DataTable rows={data.services} onRowClick={(r) => navigate(`/service/${r.id}`)} columns={[
          { key: "order_no", header: "شماره", render: (r) => <span className="ltr">{r.order_no}</span> },
          { key: "received_date", header: "تاریخ دریافت", render: (r) => formatDate(r.received_date) },
          { key: "problem", header: "مشکل", render: (r) => <span className="line-clamp-1">{r.problem}</span> },
          { key: "total", header: "مبلغ", align: "end", render: (r) => formatMoney(r.total) },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={SERVICE_STATUS} value={r.status} /> },
        ]} />}
      </div>
      <p className="text-xs text-slate-400"><Link to="/customers">← فهرست مشتریان</Link></p>
      <CustomerForm open={edit} customer={c} onClose={() => setEdit(false)} onSaved={() => { setEdit(false); reload(); }} />
      <PaymentForm open={pay} customer={c} onClose={() => setPay(false)} onSaved={() => { setPay(false); reload(); }} />
      <ConfirmDialog open={del} danger title="حذف مشتری" message={`آیا از حذف «${c.full_name}» مطمئن هستید؟`} confirmLabel="حذف" onClose={() => setDel(false)}
        onConfirm={async () => {
          try { await rpc("customers.delete", { id: c.id }); toast.success("مشتری حذف شد"); navigate("/customers"); }
          catch (e) { toast.error(errorMessage(e)); setDel(false); }
        }} />
    </div>
  );
}
