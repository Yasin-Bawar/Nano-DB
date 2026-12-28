import { useState } from "react";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { formatMoney, todayIso } from "../lib/format";
import { PAYMENT_METHODS } from "../lib/labels";
import { Modal } from "../components/Modal";
import { CustomerPicker, DateInput, MoneyInput, type CustomerOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Button, ErrorBox, Field, Select, Textarea } from "../components/ui";

export interface Party {
  kind: "customer" | "supplier";
  id: string;
  name: string;
  balance?: number;
}

/**
 * Take money from a customer, or pay a supplier.
 *
 * `credit` is deliberately missing from the methods here. A payment is money
 * that moved; «نسیه» is the absence of one, and belongs on the sale rather than
 * in the payment ledger.
 *
 * The party may be fixed — opened from an account page — or picked here, which
 * is how the payments screen takes a receipt from whoever walks in.
 */
export default function PaymentForm({
  open,
  direction,
  party,
  onClose,
  onSaved,
}: {
  open: boolean;
  direction: "in" | "out";
  /** Fixed party, or `null` to pick one. */
  party: Party | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [date, setDate] = useState<string | null>(todayIso());
  const [amount, setAmount] = useState<number | null>(null);
  const [method, setMethod] = useState("cash");
  const [note, setNote] = useState("");
  const [picked, setPicked] = useState<CustomerOption | null>(null);
  const [supplierId, setSupplierId] = useState("");
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const suppliers = useRpc<any[]>("suppliers.list", {}, open && !party && direction === "out");

  const [lastOpen, setLastOpen] = useState(false);
  if (open !== lastOpen) {
    setLastOpen(open);
    if (open) {
      setDate(todayIso());
      // Pre-filling the amount with what is owed is the common case and saves
      // typing; it stays editable for a part payment.
      setAmount(party?.balance && party.balance > 0 ? party.balance : null);
      setMethod("cash");
      setNote("");
      setPicked(null);
      setSupplierId("");
      setErr(null);
    }
  }

  const partyId = party?.id ?? (direction === "in" ? picked?.id : supplierId) ?? "";
  const partyName = party?.name ?? (direction === "in" ? picked?.full_name : suppliers.data?.find((s) => s.id === supplierId)?.name);
  const owed = party?.balance ?? picked?.balance ?? null;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      await rpc("payments.create", {
        payment_date: date,
        direction,
        party_kind: party?.kind ?? (direction === "in" ? "customer" : "supplier"),
        party_id: partyId,
        amount,
        method,
        note: note.trim() || null,
      });
      toast.success(direction === "in" ? "دریافت ثبت شد" : "پرداخت ثبت شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const fieldError = (f: string) => (err?.field === f ? err.message : null);
  const remaining = owed !== null && amount ? owed - amount : null;

  return (
    <Modal
      open={open}
      onClose={onClose}
      size="md"
      title={direction === "in" ? "دریافت پول از مشتری" : "پرداخت به تأمین‌کننده"}
    >
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />

        {party ? (
          <div className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm">
            <span className="font-medium">{party.name}</span>
            {owed !== null && owed !== 0 && (
              <span className="num ms-2 text-xs text-slate-500">مانده: {formatMoney(owed)}</span>
            )}
          </div>
        ) : direction === "in" ? (
          <Field label="مشتری" required error={fieldError("party_id")}>
            <CustomerPicker
              value={picked}
              onPick={(c) => {
                setPicked(c);
                if (c.balance && c.balance > 0) setAmount(c.balance);
              }}
              onClear={() => setPicked(null)}
              autoFocus
              invalid={!!fieldError("party_id")}
            />
          </Field>
        ) : (
          <Field label="تأمین‌کننده" required error={fieldError("party_id")}>
            <Select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
              <option value="">— انتخاب کنید —</option>
              {(suppliers.data ?? []).map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </Select>
          </Field>
        )}

        <div className="grid gap-4 md:grid-cols-3">
          <Field label="تاریخ" required>
            <DateInput value={date} onChange={setDate} />
          </Field>
          <Field label="مبلغ" required error={fieldError("amount")}>
            <MoneyInput value={amount} onChange={setAmount} />
          </Field>
          <Field label="روش">
            <Select value={method} onChange={(e) => setMethod(e.target.value)}>
              {Object.entries(PAYMENT_METHODS)
                .filter(([k]) => k !== "credit")
                .map(([k, label]) => (
                  <option key={k} value={k}>
                    {label}
                  </option>
                ))}
            </Select>
          </Field>
        </div>

        {remaining !== null && (
          <p className="text-sm text-slate-600">
            مانده پس از این {direction === "in" ? "دریافت" : "پرداخت"}:{" "}
            <span className="num font-medium">{formatMoney(Math.max(0, remaining))}</span>
            {remaining < 0 && <span className="text-amber-700"> — بیشتر از مانده حساب است</span>}
          </p>
        )}

        <Field label="یادداشت">
          <Textarea rows={2} value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>

        <div className="flex justify-end gap-2 border-t border-slate-100 pt-4">
          <Button type="button" onClick={onClose}>
            انصراف
          </Button>
          <Button type="submit" variant="primary" loading={busy} disabled={!partyId || !amount || amount <= 0}>
            ثبت {partyName ? `برای ${partyName}` : ""}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
