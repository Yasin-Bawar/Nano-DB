import { useEffect, useState } from "react";
import { Button, ErrorBox } from "../components/ui";
import { Modal } from "../components/Modal";
import { ApiError, rpc } from "../lib/api";
import { CustomerFields, EMPTY_CUSTOMER, customerPayload } from "./CustomerFields";

/**
 * Add or edit a customer on his own, outside an invoice — correcting a phone
 * number, or registering someone before he buys.
 */
export function CustomerModal({
  open,
  customer,
  onClose,
  onSaved,
}: {
  open: boolean;
  customer?: Record<string, any> | null;
  onClose: () => void;
  onSaved: (c: any) => void;
}) {
  const [f, setF] = useState<Record<string, any>>({ ...EMPTY_CUSTOMER });
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setErr(null);
    setF(
      customer
        ? { ...EMPTY_CUSTOMER, ...Object.fromEntries(Object.entries(customer).map(([k, v]) => [k, v ?? ""])) }
        : { ...EMPTY_CUSTOMER },
    );
  }, [open, customer]);

  const save = async () => {
    setErr(null);
    setSaving(true);
    try {
      const row: Record<string, any> = customerPayload(f);
      if (customer?.id) row.id = customer.id;
      onSaved(await rpc("customers.save", { row }));
    } catch (e: any) {
      setErr(e);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={customer ? "ویرایش مشتری" : "مشتری جدید"}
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
      <CustomerFields
        value={f}
        onChange={(k, v) => setF((s) => ({ ...s, [k]: v }))}
        error={(k) => (err?.field === k ? err.message : null)}
      />
    </Modal>
  );
}
