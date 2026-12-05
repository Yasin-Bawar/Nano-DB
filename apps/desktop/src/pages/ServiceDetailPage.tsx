import { useEffect, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { ArrowRight, Printer } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { formatDate, formatDateTime } from "../lib/format";
import { SERVICE_STATUS, SYNC_STATE, WARRANTY_STATUS } from "../lib/labels";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { ServiceReceiptPrint } from "../print/ServiceReceipt";
import { printNow } from "../print/PrintArea";
import { ServiceForm } from "./ServiceForm";

export default function ServiceDetailPage() {
  const { id } = useParams();
  const nav = useNavigate();
  const [params, setParams] = useSearchParams();
  const { data, loading, error, reload } = useRpc<any>("service.get", { id });
  const [printing, setPrinting] = useState(false);
  useEffect(() => {
    const after = () => setPrinting(false);
    window.addEventListener("afterprint", after);
    return () => window.removeEventListener("afterprint", after);
  }, []);
  useEffect(() => {
    if (data && params.get("print") === "1") {
      setParams({}, { replace: true });
      setPrinting(true);
      printNow();
    }
  }, [data, params, setParams]);
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error ?? "سفارش پیدا نشد"} />;
  const { order: o, customer, bicycle, battery, warranty } = data;
  return (
    <div>
      <PageHeader title={`سفارش سرویس ${o.order_no}`}
        subtitle={<span className="flex items-center gap-2"><StatusBadge map={SERVICE_STATUS} value={o.status} /><StatusBadge map={SYNC_STATE} value={o.sync_state} /></span>}
        actions={<>
          <Button icon={<ArrowRight className="size-4" />} onClick={() => nav(-1)}>بازگشت</Button>
          <Button icon={<Printer className="size-4" />} onClick={() => { setPrinting(true); printNow(); }}>چاپ رسید</Button>
        </>} />
      <div className="grid gap-4 xl:grid-cols-[1fr_320px]">
        <Card>
          <ServiceForm key={o.version} order={o} customer={customer} onSaved={() => reload()} />
        </Card>
        <div className="space-y-4">
          <Card title="مشتری">
            <InfoRow label="نام"><Link to={`/customers/${customer?.id}`} className="text-brand-700 hover:underline">{customer?.full_name}</Link></InfoRow>
            <InfoRow label="تلفن"><span className="ltr">{customer?.phone}</span></InfoRow>
          </Card>
          {(bicycle || battery) && (
            <Card title="جنس">
              {bicycle && <>
                <InfoRow label="بایسکل">{bicycle.brand} {bicycle.model} {bicycle.color ?? ""}</InfoRow>
                <InfoRow label="شاسی"><span className="ltr">{bicycle.frame_serial}</span></InfoRow>
                {bicycle.motor_serial && <InfoRow label="موتور"><span className="ltr">{bicycle.motor_serial}</span></InfoRow>}
              </>}
              {battery && <>
                <InfoRow label="بتری">{battery.brand} {battery.voltage}V {battery.capacity_ah}Ah</InfoRow>
                <InfoRow label="سریال"><span className="ltr">{battery.serial}</span></InfoRow>
              </>}
            </Card>
          )}
          {warranty && (
            <Card title="گرانتی">
              <InfoRow label="شماره"><Link to={`/warranties/${warranty.id}`} className="ltr text-brand-700 hover:underline">{warranty.warranty_no}</Link></InfoRow>
              <InfoRow label="وضعیت"><StatusBadge map={WARRANTY_STATUS} value={warranty.status === "active" && warranty.end_date < o.received_date ? "expired" : warranty.status} /></InfoRow>
              <InfoRow label="ختم">{formatDate(warranty.end_date)}</InfoRow>
            </Card>
          )}
          <Card title="سابقه">
            <InfoRow label="ثبت">{formatDateTime(o.created_at)}</InfoRow>
            <InfoRow label="آخرین تغییر">{formatDateTime(o.updated_at)}</InfoRow>
            <InfoRow label="نسخه">{o.version}</InfoRow>
          </Card>
        </div>
      </div>
      {printing && <ServiceReceiptPrint data={data} />}
    </div>
  );
}
