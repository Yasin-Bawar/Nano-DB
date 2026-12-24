// Mirror of `crates/nano-shared/src/permissions.rs`. Kept in step by hand; the
// test in `src/test/permissions.test.ts` checks every one has a label and sits
// in exactly one group.
export type Permission =
  | "customers.view"
  | "customers.edit"
  | "sales.view"
  | "sales.create"
  | "sales.void"
  | "service.view"
  | "service.edit"
  | "repairs.view"
  | "repairs.edit"
  | "repairs.fix"
  | "parts.view"
  | "parts.edit"
  | "stock.view"
  | "stock.move"
  | "stock.count"
  | "production.record"
  | "parts_sales.view"
  | "parts_sales.create"
  | "payments.view"
  | "payments.edit"
  | "expenses.view"
  | "expenses.edit"
  | "purchasing.view"
  | "purchasing.edit"
  | "suppliers.edit"
  | "reports.view"
  | "stock_reports.view"
  | "accounting.view"
  | "stock.approve"
  | "users.manage"
  | "settings.manage"
  | "audit.view"
  | "sync.manage"
  | "backup.manage";

export const PERMISSION_LABELS: Record<Permission, string> = {
  "customers.view": "مشاهده مشتریان",
  "customers.edit": "ثبت و ویرایش مشتریان",
  "sales.view": "مشاهده فاکتورها",
  "sales.create": "ثبت فاکتور و انتقال مالکیت",
  "sales.void": "ابطال فاکتور",
  "service.view": "مشاهده سابقه آچارکشی",
  "service.edit": "ثبت مراجعه آچارکشی",
  "repairs.view": "مشاهده تعمیرات",
  "repairs.edit": "پذیرش و ثبت تعمیر",
  "repairs.fix": "ثبت ترمیم و بستن کار",
  "parts.view": "مشاهده قطعات",
  "parts.edit": "ثبت و ویرایش قطعات",
  "stock.view": "مشاهده موجودی",
  "stock.move": "ثبت حرکت انبار",
  "stock.count": "شمارش انبار",
  "production.record": "ثبت تولید روزانه",
  "parts_sales.view": "مشاهده فروش پرزه",
  "parts_sales.create": "ثبت فروش پرزه",
  "payments.view": "مشاهده پرداخت‌ها",
  "payments.edit": "ثبت دریافت و پرداخت",
  "expenses.view": "مشاهده مصارف",
  "expenses.edit": "ثبت مصارف",
  "purchasing.view": "مشاهده خریدها",
  "purchasing.edit": "ثبت خرید و رسید",
  "suppliers.edit": "مدیریت تأمین‌کنندگان",
  "reports.view": "گزارش‌ها",
  "stock_reports.view": "گزارش‌های انبار",
  "accounting.view": "حسابداری و سود",
  "stock.approve": "تأیید ارسال به فروشگاه",
  "users.manage": "مدیریت کارمندان",
  "settings.manage": "تنظیمات فروشگاه",
  "audit.view": "مشاهده گزارش رویدادها",
  "sync.manage": "مدیریت همگام‌سازی و تعارض‌ها",
  "backup.manage": "پشتیبان‌گیری و بازیابی",
};

export const PERMISSION_GROUPS: { title: string; items: Permission[] }[] = [
  { title: "مشتریان", items: ["customers.view", "customers.edit"] },
  { title: "فاکتور", items: ["sales.view", "sales.create", "sales.void"] },
  { title: "آچارکشی", items: ["service.view", "service.edit"] },
  { title: "تعمیرات", items: ["repairs.view", "repairs.edit", "repairs.fix"] },
  { title: "قطعات", items: ["parts.view", "parts.edit"] },
  { title: "انبار", items: ["stock.view", "stock.move", "stock.count", "production.record"] },
  { title: "فروش پرزه", items: ["parts_sales.view", "parts_sales.create"] },
  { title: "حساب و پول", items: ["payments.view", "payments.edit", "expenses.view", "expenses.edit"] },
  { title: "خرید", items: ["purchasing.view", "purchasing.edit", "suppliers.edit"] },
  { title: "مدیریت", items: ["reports.view", "stock_reports.view", "accounting.view", "stock.approve", "users.manage", "settings.manage", "audit.view", "sync.manage", "backup.manage"] },
];

export interface SessionUser {
  id: string;
  username: string;
  full_name: string;
  role: string;
  permissions: Permission[];
  must_change_password?: boolean;
}

export function can(user: SessionUser | null | undefined, p: Permission) {
  return !!user && user.permissions.includes(p);
}
