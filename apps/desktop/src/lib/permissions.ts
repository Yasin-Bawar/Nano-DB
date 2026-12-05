export type Permission =
  | "customers.view"
  | "customers.edit"
  | "inventory.view"
  | "inventory.edit"
  | "inventory.view_cost"
  | "sales.view"
  | "sales.create"
  | "sales.void"
  | "sales.discount"
  | "payments.view"
  | "payments.create"
  | "payments.void"
  | "warranties.view"
  | "warranties.edit"
  | "service.view"
  | "service.edit"
  | "reports.view"
  | "users.manage"
  | "settings.manage"
  | "audit.view"
  | "sync.manage"
  | "backup.manage";

export const PERMISSION_LABELS: Record<Permission, string> = {
  "customers.view": "مشاهده مشتریان",
  "customers.edit": "ثبت و ویرایش مشتریان",
  "inventory.view": "مشاهده گدام",
  "inventory.edit": "ثبت و ویرایش اجناس گدام",
  "inventory.view_cost": "مشاهده قیمت خرید و مفاد",
  "sales.view": "مشاهده فروشات",
  "sales.create": "ثبت فاکتور فروش",
  "sales.void": "ابطال فاکتور",
  "sales.discount": "تخفیف و تغییر قیمت",
  "payments.view": "مشاهده پرداخت‌ها",
  "payments.create": "ثبت پرداخت",
  "payments.void": "ابطال پرداخت",
  "warranties.view": "مشاهده گرانتی‌ها",
  "warranties.edit": "ابطال گرانتی",
  "service.view": "مشاهده سرویس و ترمیم",
  "service.edit": "ثبت و ویرایش سرویس",
  "reports.view": "گزارش‌ها",
  "users.manage": "مدیریت کارمندان",
  "settings.manage": "تنظیمات فروشگاه",
  "audit.view": "مشاهده گزارش رویدادها",
  "sync.manage": "مدیریت همگام‌سازی و تعارض‌ها",
  "backup.manage": "پشتیبان‌گیری و بازیابی",
};

export const PERMISSION_GROUPS: { title: string; items: Permission[] }[] = [
  { title: "مشتریان", items: ["customers.view", "customers.edit"] },
  { title: "گدام", items: ["inventory.view", "inventory.edit", "inventory.view_cost"] },
  { title: "فروش", items: ["sales.view", "sales.create", "sales.discount", "sales.void"] },
  { title: "پرداخت", items: ["payments.view", "payments.create", "payments.void"] },
  { title: "گرانتی و سرویس", items: ["warranties.view", "warranties.edit", "service.view", "service.edit"] },
  { title: "مدیریت", items: ["reports.view", "users.manage", "settings.manage", "audit.view", "sync.manage", "backup.manage"] },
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
