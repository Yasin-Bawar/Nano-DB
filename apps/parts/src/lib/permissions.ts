// Mirror of the `Domain::Stock` and `Domain::Shared` half of
// `crates/nano-shared/src/permissions.rs`. Kept in step by hand; the test in
// `src/test/permissions.test.ts` checks every one has a label and sits in
// exactly one group. The sales permissions are deliberately absent: this
// application never grants them and the core refuses them for the warehouse
// role anyway.
export type Permission =
  | "parts.view"
  | "parts.edit"
  | "stock.view"
  | "stock.move"
  | "stock.count"
  | "stock.approve"
  | "production.record"
  | "parts_sales.view"
  | "parts_sales.create"
  | "purchasing.view"
  | "purchasing.edit"
  | "suppliers.edit"
  | "stock_reports.view"
  | "expenses.view"
  | "expenses.edit"
  | "payments.view"
  | "payments.edit"
  | "accounting.view"
  | "customers.view"
  | "customers.edit"
  | "users.manage"
  | "settings.manage"
  | "audit.view"
  | "sync.manage"
  | "backup.manage";

export const PERMISSION_LABELS: Record<Permission, string> = {
  "parts.view": "مشاهده قطعات",
  "parts.edit": "ثبت و ویرایش قطعات",
  "stock.view": "مشاهده موجودی",
  "stock.move": "ثبت حرکت انبار",
  "stock.count": "شمارش انبار",
  "stock.approve": "تأیید ارسال به فروشگاه",
  "production.record": "ثبت تولید روزانه",
  "parts_sales.view": "مشاهده فروش پرزه",
  "parts_sales.create": "ثبت فروش پرزه",
  "purchasing.view": "مشاهده خریدها",
  "purchasing.edit": "ثبت خرید و رسید",
  "suppliers.edit": "مدیریت تأمین‌کنندگان",
  "stock_reports.view": "گزارش‌های انبار",
  "expenses.view": "مشاهده مصارف",
  "expenses.edit": "ثبت مصارف",
  "payments.view": "مشاهده پرداخت‌ها",
  "payments.edit": "ثبت دریافت و پرداخت",
  "accounting.view": "حسابداری و سود",
  "customers.view": "مشاهده مشتریان",
  "customers.edit": "ثبت و ویرایش مشتریان",
  "users.manage": "مدیریت کاربران",
  "settings.manage": "تنظیمات",
  "audit.view": "مشاهده گزارش رویدادها",
  "sync.manage": "مدیریت همگام‌سازی و تعارض‌ها",
  "backup.manage": "پشتیبان‌گیری و بازیابی",
};

export const PERMISSION_GROUPS: { title: string; items: Permission[] }[] = [
  { title: "قطعات", items: ["parts.view", "parts.edit"] },
  { title: "انبار", items: ["stock.view", "stock.move", "stock.count", "production.record"] },
  { title: "فروش پرزه", items: ["parts_sales.view", "parts_sales.create"] },
  { title: "مشتریان", items: ["customers.view", "customers.edit"] },
  { title: "حساب و پول", items: ["payments.view", "payments.edit", "expenses.view", "expenses.edit"] },
  { title: "خرید", items: ["purchasing.view", "purchasing.edit", "suppliers.edit"] },
  {
    title: "مدیریت",
    // `stock.approve` sits with the owner's permissions, not the warehouse's:
    // the point of the approval is that the person sending the goods is not
    // the person who agreed to it.
    // `accounting.view` sits here beside `stock.approve` for the same reason:
    // what the shop earns on a part is the owner's business. An administrator
    // can still grant it to an individual user.
    items: [
      "stock.approve",
      "accounting.view",
      "stock_reports.view",
      "users.manage",
      "settings.manage",
      "audit.view",
      "sync.manage",
      "backup.manage",
    ],
  },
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
