import { useEffect, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { ArrowRight, Ban, Printer, ShieldCheck, Wallet } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { formatDate, formatDateTime, formatMoney, formatNumber } from "../lib/format";
import { ITEM_TYPES, PAYMENT_METHODS, PAYMENT_STATUS, SALE_STATUS, SYNC_STATE, WARRANTY_STATUS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { InvoicePrint } from "../print/InvoicePrint";
import { WarrantyCardsPrint } from "../print/WarrantyCard";
import { printNow } from "../print/PrintArea";
import { PaymentForm } from "./PaymentForm";

export default function SaleDetailPage() {
  const { id } = useParams();
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const [params, setParams] = useSearchParams();
  const { data, loading, error, reload } = useRpc<any>("sales.get", { id });
  const [printing, setPrinting] = useState<"invoice" | "warranty" | null>(null);
  const [voidOpen, setVoidOpen] = useState(false);
  const [payOpen, setPayOpen] = useState(false);
  const [voidPayment, setVoidPayment] = useState<any | null>(null);

  const doPrint = (what: "invoice" | "warranty") => {
    setPrinting(what);
    printNow();
  };
  useEffect(() => {
    const after = () => setPrinting(null);
    window.addEventListener("afterprint", after);
    return () => window.removeEventListener("afterprint", after);
  }, []);
  useEffect(() => {
    if (data && params.get("print") === "1") {
      setParams({}, { replace: true });
      doPrint("invoice");
    }
  }, [data, params, setParams]);

  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error ?? "فاکتور پیدا نشد"} />;
  const { sale, items, customer, payments, warranties, paid, balance, store } = data;
  const voided = sale.status === "voided";
  const activeWarranties = warranties.filter((w: any) => w.status !== "void");

  return (
    <div>
      <PageHeader
        title={`فاکتور ${sale.invoice_no}`}
        subtitle={<span className="flex items-center gap-2"><StatusBadge map={SALE_STATUS} value={sale.status} /><StatusBadge map={SYNC_STATE} value={sale.sync_state} /></span>}
        actions={<>
          <Button icon={<ArrowRight className="size-4" />} onClick={() => nav(-1)}>بازگشت</Button>
          <Button icon={<Printer className="size-4" />} onClick={() => doPrint("invoice")}>چاپ فاکتور</Button>
          {activeWarranties.length > 0 && <Button icon={<ShieldCheck className="size-4" />} onClick={() => doPrint("warranty")}>چاپ کارت گرانتی</Button>}
          {!voided && balance > 0 && can("payments.create") && <Button variant="primary" icon={<Wallet className="size-4" />} onClick={() => setPayOpen(true)}>ثبت پرداخت</Button>}
          {!voided && can("sales.void") && <Button variant="danger" icon={<Ban className="size-4" />} onClick={() => setVoidOpen(true)}>ابطال فاکتور</Button>}
        </>}
      />
      {voided && <div className="mb-4 rounded-lg border border-red-200 bg-red-50 p-3 text-sm text-red-800">این فاکتور باطل شده است. دلیل: {sale.void_reason}</div>}
      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="مشتری">
          <InfoRow label="نام"><Link className="text-brand-700 hover:underline" to={`/customers/${customer?.id}`}>{customer?.full_name}</Link></InfoRow>
          <InfoRow label="تلفن"><span className="ltr">{customer?.phone}</span></InfoRow>
          <InfoRow label="آدرس">{customer?.address ?? "—"}</InfoRow>
        </Card>
        <Card title="فاکتور">
          <InfoRow label="تاریخ">{formatDate(sale.sale_date)}</InfoRow>
          <InfoRow label="فروشنده">{sale.seller_name ?? "—"}</InfoRow>
          <InfoRow label="ثبت">{formatDateTime(sale.created_at)}</InfoRow>
          {sale.notes && <InfoRow label="یادداشت">{sale.notes}</InfoRow>}
        </Card>
        <Card title="حساب">
          <InfoRow label="جمع">{formatMoney(sale.subtotal)}</InfoRow>
          <InfoRow label="تخفیف">{formatMoney(sale.discount)}</InfoRow>
          <InfoRow label="مجموع"><b>{formatMoney(sale.total)}</b></InfoRow>
          <InfoRow label="پرداخت شده">{formatMoney(paid)}</InfoRow>
          <InfoRow label="باقی‌مانده"><b className={balance > 0 && !voided ? "text-red-600" : ""}>{formatMoney(balance)}</b></InfoRow>
        </Card>
      </div>
      <div className="mt-4 space-y-4">
        <Card title="اقلام فاکتور" padded={false}>
          <DataTable rows={items} columns={[
            { key: "description", header: "شرح", render: (r) => <span className="latin-digits font-medium">{r.description}</span> },
            { key: "item_type", header: "نوع", render: (r) => ITEM_TYPES[r.item_type] },
            { key: "serial", header: "سریال", render: (r) => <span className="ltr text-xs">{r.serial ?? "—"}</span> },
            { key: "quantity", header: "تعداد", align: "end", render: (r) => formatNumber(r.quantity) },
            { key: "unit_price", header: "قیمت واحد", align: "end", render: (r) => formatMoney(r.unit_price) },
            { key: "discount", header: "تخفیف", align: "end", render: (r) => (r.discount ? formatMoney(r.discount) : "—") },
            { key: "line_total", header: "جمع", align: "end", render: (r) => <b>{formatMoney(r.line_total)}</b> },
          ]} />
        </Card>
        <Card title="پرداخت‌ها" padded={false}>
          <DataTable rows={payments} empty="پرداختی ثبت نشده (فروش قرضه)" rowClassName={(r) => (r.status === "voided" ? "opacity-60 line-through" : undefined)} columns={[
            { key: "receipt_no", header: "رسید", render: (r) => <span className="ltr">{r.receipt_no}</span> },
            { key: "payment_date", header: "تاریخ", render: (r) => formatDate(r.payment_date) },
            { key: "method", header: "روش", render: (r) => PAYMENT_METHODS[r.method] ?? r.method },
            { key: "reference", header: "مرجع", render: (r) => <span className="ltr">{r.reference ?? ""}</span> },
            { key: "received_by_name", header: "دریافت کننده" },
            { key: "amount", header: "مبلغ", align: "end", render: (r) => formatMoney(r.amount) },
            { key: "status", header: "وضعیت", render: (r) => <span title={r.void_reason ?? ""}><StatusBadge map={PAYMENT_STATUS} value={r.status} /></span> },
            ...(can("payments.void") ? [{ key: "x", header: "", sortable: false, render: (r: any) => r.status === "valid" && (
              <Button size="sm" variant="ghost" onClick={() => setVoidPayment(r)}>ابطال</Button>
            ) }] : []),
          ]} />
        </Card>
        {warranties.length > 0 && (
          <Card title="گرانتی‌ها" padded={false}>
            <DataTable rows={warranties} onRowClick={(r) => nav(`/warranties/${r.id}`)} columns={[
              { key: "warranty_no", header: "شماره", render: (r) => <span className="ltr">{r.warranty_no}</span> },
              { key: "description", header: "جنس" },
              { key: "start_date", header: "شروع", render: (r) => formatDate(r.start_date) },
              { key: "end_date", header: "ختم", render: (r) => formatDate(r.end_date) },
              { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={WARRANTY_STATUS} value={r.status} /> },
            ]} />
          </Card>
        )}
      </div>

      {printing === "invoice" && <InvoicePrint data={data} />}
      {printing === "warranty" && <WarrantyCardsPrint cards={activeWarranties.map((w: any) => ({ w: { ...w, invoice_no: sale.invoice_no }, customer, store }))} />}

      <PaymentForm open={payOpen} customer={customer} sale={{ id: sale.id, invoice_no: sale.invoice_no, balance }} onClose={() => setPayOpen(false)} onSaved={() => { setPayOpen(false); reload(); }} />
      <ConfirmDialog open={voidOpen} danger requireReason title="ابطال فاکتور" confirmLabel="ابطال فاکتور"
        message={<>با ابطال فاکتور <b className="ltr">{sale.invoice_no}</b> اجناس به گدام برمی‌گردند و گرانتی‌ها باطل می‌شوند. پرداخت‌های ثبت شده جداگانه باید باطل یا مسترد شوند. این عمل قابل برگشت نیست.</>}
        onClose={() => setVoidOpen(false)}
        onConfirm={async (reason) => {
          try {
            const r = await rpc<any>("sales.void", { id: sale.id, reason });
            toast.success("فاکتور باطل شد");
            if (r.payments_remaining > 0) toast.info(`پرداخت‌های معتبر این فاکتور (${formatMoney(r.payments_remaining)}) را بررسی کنید.`);
            setVoidOpen(false);
            reload();
          } catch (e: any) { toast.error(e.message); }
        }} />
      <ConfirmDialog open={!!voidPayment} danger requireReason title="ابطال پرداخت" confirmLabel="ابطال پرداخت"
        message={<>رسید <b className="ltr">{voidPayment?.receipt_no}</b> به مبلغ {formatMoney(voidPayment?.amount)} باطل شود؟</>}
        onClose={() => setVoidPayment(null)}
        onConfirm={async (reason) => {
          try {
            await rpc("payments.void", { id: voidPayment.id, reason });
            toast.success("پرداخت باطل شد");
            setVoidPayment(null);
            reload();
          } catch (e: any) { toast.error(e.message); }
        }} />
    </div>
  );
}
