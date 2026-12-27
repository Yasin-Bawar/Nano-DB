import { Field, Input, Textarea } from "../components/ui";

/** Everything the shop writes about a person. Mirrors `customers::FIELDS`. */
export const CUSTOMER_KEYS = [
  "full_name",
  "father_name",
  "grandfather_name",
  "phone",
  "phone2",
  "national_id",
  "province",
  "address",
  "notes",
] as const;

/**
 * What the invoice form insists on. A second phone is optional because many
 * customers only have one, and a note is a note.
 */
export const CUSTOMER_REQUIRED: Record<string, string> = {
  full_name: "نام کامل",
  father_name: "نام پدر",
  grandfather_name: "نام پدرکلان",
  phone: "شماره تماس",
  national_id: "شماره تذکره",
  province: "ولایت",
  address: "آدرس",
};

export const EMPTY_CUSTOMER: Record<string, string> = Object.fromEntries(CUSTOMER_KEYS.map((k) => [k, ""]));

/** Strip the empty strings the server would reject and keep only real fields. */
export function customerPayload(f: Record<string, any>) {
  return Object.fromEntries(
    CUSTOMER_KEYS.filter((k) => f[k] !== undefined).map((k) => [k, f[k] === "" ? null : f[k]]),
  );
}

/**
 * The customer section, used on a new invoice and again when a motorcycle is
 * handed to someone who has never been in the shop before.
 *
 * `requireAll` is what the invoice form passes: there the shop wants the whole
 * record, while a quick ownership transfer only needs a name and a number.
 */
export function CustomerFields({
  value,
  onChange,
  error,
  disabled,
  requireAll,
}: {
  value: Record<string, any>;
  onChange: (key: string, v: string) => void;
  error: (key: string) => string | null;
  disabled?: boolean;
  requireAll?: boolean;
}) {
  const req = (key: string) => (requireAll ? key in CUSTOMER_REQUIRED : key === "full_name" || key === "phone");

  const text = (key: string, label: string, opts: { ltr?: boolean; hint?: string; placeholder?: string } = {}) => (
    <Field label={label} required={req(key)} error={error(key)} hint={opts.hint}>
      <Input
        value={value[key] ?? ""}
        disabled={disabled}
        placeholder={opts.placeholder}
        className={opts.ltr ? "ltr text-left" : undefined}
        onChange={(e) => onChange(key, e.target.value)}
      />
    </Field>
  );

  return (
    <div className="grid gap-4 md:grid-cols-3">
      {text("full_name", "نام کامل")}
      {text("father_name", "نام پدر")}
      {text("grandfather_name", "نام پدرکلان")}
      {text("phone", "شماره تماس", { ltr: true, placeholder: "07xx xxx xxx" })}
      {text("phone2", "شماره تماس دوم", { ltr: true })}
      {text("national_id", "شماره تذکره", { ltr: true, hint: "برای پیدا کردن مشتری در آینده" })}
      {text("province", "ولایت")}
      <Field label="آدرس" required={req("address")} error={error("address")} className="md:col-span-2">
        <Input value={value.address ?? ""} disabled={disabled} onChange={(e) => onChange("address", e.target.value)} />
      </Field>
      <Field label="یادداشت" error={error("notes")} className="md:col-span-3">
        <Textarea value={value.notes ?? ""} disabled={disabled} onChange={(e) => onChange("notes", e.target.value)} />
      </Field>
    </div>
  );
}
