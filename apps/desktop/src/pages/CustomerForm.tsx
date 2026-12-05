import { useEffect, useState } from "react";
import { Modal } from "../components/Modal";
import { Button, ErrorBox, Field, Input, Textarea } from "../components/ui";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";

const EMPTY = { full_name: "", father_name: "", phone: "", phone2: "", national_id: "", address: "", notes: "" };

export function CustomerForm({ open, customer, onClose, onSaved }: { open: boolean; customer?: any; onClose: () => void; onSaved: (c: any) => void }) {
  const [f, setF] = useState<Record<string, string>>(EMPTY);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const toast = useToast();
  useEffect(() => {
    if (open) {
      setF(customer ? Object.fromEntries(Object.keys(EMPTY).map((k) => [k, customer[k] ?? ""])) : EMPTY);
      setErr(null);
    }
  }, [open, customer]);
  const set = (k: string) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setF({ ...f, [k]: e.target.value });
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const row = await rpc("customers.save", { row: customer ? { ...f, id: customer.id } : f });
      toast.success("مشتری ذخیره شد");
      onSaved(row);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={open} onClose={onClose} title={customer ? "ویرایش مشتری" : "مشتری جدید"} footer={<><Button variant="primary" loading={busy} onClick={save}>ذخیره</Button><Button onClick={onClose}>انصراف</Button></>}>
      <form className="grid gap-4 md:grid-cols-2" onSubmit={(e) => { e.preventDefault(); save(); }}>
        {err && !err.field && <div className="md:col-span-2"><ErrorBox message={err.message} /></div>}
        <Field label="نام کامل" required error={fe("full_name")}><Input value={f.full_name} onChange={set("full_name")} /></Field>
        <Field label="نام پدر" error={fe("father_name")}><Input value={f.father_name} onChange={set("father_name")} /></Field>
        <Field label="شماره تماس" required error={fe("phone")}><Input value={f.phone} onChange={set("phone")} className="ltr text-left" placeholder="07xx xxx xxx" /></Field>
        <Field label="شماره تماس دوم" error={fe("phone2")}><Input value={f.phone2} onChange={set("phone2")} className="ltr text-left" /></Field>
        <Field label="شماره تذکره" error={fe("national_id")}><Input value={f.national_id} onChange={set("national_id")} className="ltr text-left" /></Field>
        <Field label="آدرس" error={fe("address")}><Input value={f.address} onChange={set("address")} /></Field>
        <Field label="یادداشت" className="md:col-span-2" error={fe("notes")}><Textarea value={f.notes} onChange={set("notes")} /></Field>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}
