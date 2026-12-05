import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, Ban, Printer, Wrench } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { daysUntil, formatDate, formatNumber } from "../lib/format";
import { SERVICE_STATUS, WARRANTY_STATUS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Button, Card, ErrorBox, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { WarrantyCardBody, WarrantyCardsPrint } from "../print/WarrantyCard";
import { printNow } from "../print/PrintArea";

export default function WarrantyDetailPage() {
  const { id } = useParams();
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const { data, loading, error, reload } = useRpc<any>("warranties.get", { id });
  const [printing, setPrinting] = useState(false);
  const [voidOpen, setVoidOpen] = useState(false);
  useEffect(() => {
    const after = () => setPrinting(false);
    window.addEventListener("afterprint", after);
    return () => window.removeEventListener("afterprint", after);
  }, []);
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error ?? "گرانتی پیدا نشد"} />;
  const { warranty: w, customer, item, services, store } = data;
  const card = { w, customer, item, store };
  return (
    <div>
      <PageHeader title={`گرانتی ${w.warranty_no}`}
        subtitle={<span className="flex items-center gap-2"><StatusBadge map={WARRANTY_STATUS} value={w.status} />
          {w.status === "active" && <span className="text-sm text-slate-500">{formatNumber(daysUntil(w.end_date))} روز باقی‌مانده</span>}</span>}
        actions={<>
          <Button icon={<ArrowRight className="size-4" />} onClick={() => nav(-1)}>بازگشت</Button>
          <Button icon={<Printer className="size-4" />} onClick={() => { setPrinting(true); printNow(); }}>چاپ کارت</Button>
          {w.status === "active" && can("service.edit") && (
            <Button variant="primary" icon={<Wrench className="size-4" />} onClick={() => nav(`/service?new=1&warranty=${w.id}`)}>ادعای گرانتی (سرویس)</Button>
          )}
          {w.status !== "void" && can("warranties.edit") && <Button variant="danger" icon={<Ban className="size-4" />} onClick={() => setVoidOpen(true)}>ابطال</Button>}
        </>} />
      <div className="grid gap-4 xl:grid-cols-[minmax(0,720px)_1fr]">
        <div className="rounded-xl bg-white p-4 shadow-sm">
          <WarrantyCardBody {...card} />
        </div>
        <div className="space-y-4">
          <Card title="پیوندها">
            <div className="space-y-2 text-sm">
              <div>مشتری: <Link to={`/customers/${customer?.id}`} className="text-brand-700 hover:underline">{customer?.full_name}</Link></div>
              {w.sale_id && <div>فاکتور: <Link to={`/sales/${w.sale_id}`} className="ltr text-brand-700 hover:underline">{w.invoice_no}</Link></div>}
              {item && <div>جنس: <Link to={w.item_type === "bicycle" ? `/bicycles?open=${item.id}` : `/batteries?open=${item.id}`} className="text-brand-700 hover:underline">{w.description}</Link></div>}
            </div>
          </Card>
          <Card title="سوابق سرویس تحت این گرانتی" padded={false}>
            <DataTable rows={services} empty="ادعای گرانتی ثبت نشده" onRowClick={(r) => nav(`/service/${r.id}`)} columns={[
              { key: "order_no", header: "شماره", render: (r) => <span className="ltr">{r.order_no}</span> },
              { key: "received_date", header: "تاریخ", render: (r) => formatDate(r.received_date) },
              { key: "problem", header: "مشکل" },
              { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={SERVICE_STATUS} value={r.status} /> },
            ]} />
          </Card>
        </div>
      </div>
      {printing && <WarrantyCardsPrint cards={[card]} />}
      <ConfirmDialog open={voidOpen} danger requireReason title="ابطال گرانتی" confirmLabel="ابطال گرانتی"
        message={<>گرانتی <b className="ltr">{w.warranty_no}</b> باطل شود؟ پس از ابطال، ادعای گرانتی برای این جنس پذیرفته نمی‌شود.</>}
        onClose={() => setVoidOpen(false)}
        onConfirm={async (reason) => {
          try {
            await rpc("warranties.void", { id: w.id, reason });
            toast.success("گرانتی باطل شد");
            setVoidOpen(false);
            reload();
          } catch (e: any) { toast.error(e.message); }
        }} />
    </div>
  );
}
