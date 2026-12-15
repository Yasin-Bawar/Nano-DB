import { useState } from "react";
import { Modal } from "../components/Modal";
import { Button, ErrorBox, Field, Input } from "../components/ui";
import { useToast } from "../components/Toast";
import { errorMessage, rpc } from "../lib/api";
import { useAuth } from "../context/AuthContext";

export function ChangePasswordModal({ open, forced, onClose }: { open: boolean; forced?: boolean; onClose: () => void }) {
  const { refreshUser } = useAuth();
  const toast = useToast();
  const [form, setForm] = useState({ old_password: "", new_password: "", confirm: "" });
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    if (form.new_password !== form.confirm) return setError("تکرار رمز عبور مطابقت ندارد");
    setBusy(true);
    setError(null);
    try {
      await rpc("auth.change_password", { old_password: form.old_password, new_password: form.new_password });
      toast.success("رمز عبور تغییر کرد");
      setForm({ old_password: "", new_password: "", confirm: "" });
      await refreshUser();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={forced ? () => {} : onClose}
      size="sm"
      title={forced ? "لطفاً رمز عبور خود را تغییر دهید" : "تغییر رمز عبور"}
      footer={
        <>
          <Button variant="primary" loading={busy} onClick={submit}>ذخیره</Button>
          {!forced && <Button onClick={onClose}>انصراف</Button>}
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); submit(); }}>
        {forced && <p className="text-sm text-slate-600">رمز عبور شما توسط مدیر تعیین شده است. برای امنیت، یک رمز جدید انتخاب کنید.</p>}
        <ErrorBox message={error} />
        <Field label="رمز عبور فعلی" required>
          <Input type="password" value={form.old_password} onChange={(e) => setForm({ ...form, old_password: e.target.value })} />
        </Field>
        <Field label="رمز عبور جدید" required hint="حداقل ۸ حرف، شامل حروف و اعداد">
          <Input type="password" value={form.new_password} onChange={(e) => setForm({ ...form, new_password: e.target.value })} />
        </Field>
        <Field label="تکرار رمز عبور جدید" required>
          <Input type="password" value={form.confirm} onChange={(e) => setForm({ ...form, confirm: e.target.value })} />
        </Field>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}
