import { useEffect, useState } from "react";
import { Modal } from "../components/Modal";
import { Button, ErrorBox, Field, Input, Select } from "../components/ui";
import { CustomerPicker, DateInput, MoneyInput, type CustomerOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";
import { formatMoney, todayIso } from "../lib/format";
import { PAYMENT_METHODS } from "../lib/labels";

/** Record a payment for a customer, optionally against an invoice. */
export function PaymentForm({ open, customer, sale, onClose, onSaved }: { open: boolean; customer?: CustomerOption | null; sale?: { id: string; invoice_no: string; balance: number } | null; onClose: () => void; onSaved: (p: any) => void }) {
  const [cust, setCust] = useState<CustomerOption | null>(customer ?? null);
  const [amount, setAmount] = useState<number | null>(null);
  const [method, setMethod] = useState("cash");
  const [date, setDate] = useState<string | null>(todayIso());
  const [reference, setReference] = useState("");
  const [notes, setNotes] = useState("");
  const [saleId, setSaleId] = useState<string>("");
  const [openSales, setOpenSales] = useState<any[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const toast = useToast();

  useEffect(() => {
    if (!open) return;
    setCust(customer ?? null);
    setAmount(sale ? sale.balance : null);
    setMethod("cash");
    setDate(todayIso());
    setReference("");
    setNotes("");
    setSaleId(sale?.id ?? "");
    setErr(null);
  }, [open, customer, sale]);

  useEffect(() => {
    if (!open || !cust || sale) return setOpenSales([]);
    rpc<any>("customers.get", { id: cust.id })
      .then((d) => setOpenSales(d.sales.filter((s: any) => s.status === "completed" && s.total > s.paid)))
      .catch(() => setOpenSales([]));
  }, [open, cust, sale]);

  const save = async () => {
    if (!cust) return setErr(new ApiError("VALIDATION", "مشتری را انتخاب کنید", "customer_id"));
    setBusy(true);
    setErr(null);
    try {
      const p = await rpc("payments.create", { customer_id: cust.id, sale_id: saleId || null, amount: amount ?? 0, method, payment_date: date, reference, notes });
      toast.success("پرداخت ثبت شد");
      onSaved(p);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={open} onClose={onClose} title="ثبت پرداخت" footer={<><Button variant="primary" loading={busy} onClick={save}>ثبت پرداخت</Button><Button onClick={onClose}>انصراف</Button></>}>
      <div className="grid gap-4 md:grid-cols-2">
        {err && <div className="md:col-span-2"><ErrorBox message={err.message} /></div>}
        <Field label="مشتری" required className="md:col-span-2">
          {customer ? <Input value={customer.full_name} disabled /> : <CustomerPicker value={cust} onChange={setCust} autoFocus />}
        </Field>
        <Field label="بابت فاکتور" className="md:col-span-2" hint="اختیاری — در صورت انتخاب، از باقی‌مانده همان فاکتور کم می‌شود">
          {sale ? <Input value={`${sale.invoice_no} — باقی‌مانده ${formatMoney(sale.balance)}`} disabled className="ltr text-left" /> : (
            <Select value={saleId} onChange={(e) => { setSaleId(e.target.value); const s = openSales.find((x) => x.id === e.target.value); if (s) setAmount(s.total - s.paid); }}>
              <option value="">پرداخت عمومی حساب</option>
              {openSales.map((s) => <option key={s.id} value={s.id}>{s.invoice_no} — باقی‌مانده {formatMoney(s.total - s.paid)}</option>)}
            </Select>
          )}
        </Field>
        <Field label="مبلغ" required error={err?.field === "amount" ? err.message : null}><MoneyInput value={amount} onChange={setAmount} /></Field>
        <Field label="روش پرداخت" required>
          <Select value={method} onChange={(e) => setMethod(e.target.value)}>
            {Object.entries(PAYMENT_METHODS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        </Field>
        <Field label="تاریخ" required><DateInput value={date} onChange={setDate} /></Field>
        <Field label="شماره مرجع / حواله"><Input value={reference} onChange={(e) => setReference(e.target.value)} className="ltr text-left" /></Field>
        <Field label="یادداشت" className="md:col-span-2"><Input value={notes} onChange={(e) => setNotes(e.target.value)} /></Field>
      </div>
    </Modal>
  );
}
