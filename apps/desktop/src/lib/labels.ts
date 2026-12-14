export type Tone = "green" | "amber" | "red" | "slate" | "blue" | "violet";

type Label = { label: string; tone: Tone };

export const CHEMISTRY: Record<string, string> = {
  lithium_ion: "لیتیم-آیون",
  lifepo4: "لیتیم فسفات (LiFePO4)",
  lead_acid: "سربی-اسیدی",
  graphene: "گرافین",
  other: "سایر",
};

export const INVOICE_STATUS: Record<string, Label> = {
  completed: { label: "تکمیل شده", tone: "green" },
  voided: { label: "باطل شده", tone: "red" },
};

/// Derived by the server from the stored expiry date.
export const WARRANTY_STATE: Record<string, Label> = {
  active: { label: "گرانتی فعال", tone: "green" },
  expired: { label: "گرانتی ختم شده", tone: "slate" },
  none: { label: "بدون گرانتی", tone: "slate" },
};

/// Derived from the expiry date *and* how many free visits are left.
export const FREE_SERVICE_STATE: Record<string, Label> = {
  available: { label: "آچارکشی رایگان دارد", tone: "green" },
  used_up: { label: "مراجعه‌ها تمام شده", tone: "amber" },
  expired: { label: "مهلت ختم شده", tone: "slate" },
  none: { label: "ندارد", tone: "slate" },
};

export const ATTACHMENT_KINDS: Record<string, string> = {
  customer_photo: "عکس مشتری",
  customer_id_card: "عکس تذکره",
  invoice_paper: "عکس فاکتور کاغذی",
  customer_fingerprint: "اثر انگشت",
};

export const ROLES: Record<string, string> = {
  admin: "مدیر",
  sales: "فروشنده",
  technician: "تخنیکار",
  battery_tech: "تخنیکار باتری",
  motorcycle_tech: "تخنیکار موترسایکل",
};

export const REPAIR_KIND: Record<string, string> = {
  battery: "باتری",
  motorcycle: "موترسایکل",
};

export const REPAIR_STATUS: Record<string, Label> = {
  received: { label: "پذیرش شده", tone: "blue" },
  in_progress: { label: "در حال ترمیم", tone: "amber" },
  fixed: { label: "ترمیم شد", tone: "green" },
  not_fixable: { label: "قابل ترمیم نیست", tone: "red" },
  delivered: { label: "تحویل داده شد", tone: "slate" },
};

export const SYNC_STATE: Record<string, Label> = {
  synced: { label: "همگام", tone: "green" },
  pending: { label: "در انتظار ارسال", tone: "amber" },
  conflict: { label: "تعارض", tone: "red" },
  discarded: { label: "کنار گذاشته شده", tone: "slate" },
};

export const ENTITY_LABELS: Record<string, string> = {
  users: "کارمند",
  settings: "تنظیمات",
  customers: "مشتری",
  invoices: "فاکتور",
  repair_jobs: "پذیرش تعمیر",
  repair_problems: "مشکل تعمیر",
  ownership_transfers: "انتقال مالکیت",
  free_service_visits: "مراجعه آچارکشی",
  attachments: "تصویر",
  audit_logs: "گزارش رویداد",
};

export const AUDIT_ACTIONS: Record<string, string> = {
  "auth.login": "ورود به سیستم",
  "auth.logout": "خروج از سیستم",
  "auth.login_failed": "تلاش ناموفق ورود",
  "auth.password_changed": "تغییر رمز عبور",
  "users.created": "ایجاد کارمند",
  "users.updated": "ویرایش کارمند",
  "users.password_reset": "بازنشانی رمز کارمند",
  "settings.updated": "تغییر تنظیمات",
  "customers.created": "ثبت مشتری",
  "customers.updated": "ویرایش مشتری",
  "customers.deleted": "حذف مشتری",
  "repairs.created": "پذیرش تعمیر",
  "repairs.updated": "ویرایش پذیرش تعمیر",
  "repairs.deleted": "حذف پذیرش تعمیر",
  "repairs.problem_added": "افزودن مشکل",
  "repairs.problem_deleted": "حذف مشکل",
  "repairs.problem_fixed": "ترمیم مشکل",
  "repairs.problem_reopened": "بازکردن دوباره مشکل",
  "repairs.status_changed": "تغییر وضعیت تعمیر",
  "invoices.created": "ثبت فاکتور",
  "invoices.updated": "ویرایش فاکتور",
  "invoices.voided": "ابطال فاکتور",
  "invoices.ownership_transferred": "انتقال مالکیت",
  "invoices.visit_added": "ثبت مراجعه آچارکشی",
  "invoices.visit_updated": "ویرایش مراجعه",
  "invoices.visit_deleted": "حذف مراجعه",
  "attachments.saved": "ثبت تصویر",
  "attachments.deleted": "حذف تصویر",
  "sync.conflict_resolved": "حل تعارض همگام‌سازی",
  "sync.server_restore_recovered": "ارسال دوباره اطلاعات پس از بازیابی سرور",
  "device.registered": "اتصال به سرور مرکزی",
  "backup.created": "تهیه نسخه پشتیبان",
  "backup.restored": "بازیابی نسخه پشتیبان",
  "setup.store_created": "راه‌اندازی فروشگاه",
};
