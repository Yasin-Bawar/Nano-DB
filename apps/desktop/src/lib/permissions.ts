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
  | "reports.view"
  | "repairs.view"
  | "repairs.edit"
  | "repairs.fix"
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
  "reports.view": "گزارش‌ها",
  "repairs.view": "مشاهده تعمیرات",
  "repairs.edit": "پذیرش و ثبت تعمیر",
  "repairs.fix": "ثبت ترمیم و بستن کار",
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
  {
    title: "مدیریت",
    items: ["reports.view", "users.manage", "settings.manage", "audit.view", "sync.manage", "backup.manage"],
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
