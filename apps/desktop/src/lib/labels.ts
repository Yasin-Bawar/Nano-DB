export type Tone = "green" | "amber" | "red" | "slate" | "blue" | "violet";

type Label = { label: string; tone: Tone };

export const BICYCLE_STATUS: Record<string, Label> = {
  in_stock: { label: "موجود", tone: "green" },
  reserved: { label: "رزرو", tone: "blue" },
  sold: { label: "فروخته شده", tone: "slate" },
  in_service: { label: "در ترمیم", tone: "amber" },
  returned: { label: "مسترد شده", tone: "violet" },
  written_off: { label: "از رده خارج", tone: "red" },
};

export const BATTERY_STATUS: Record<string, Label> = {
  in_stock: { label: "موجود", tone: "green" },
  installed: { label: "نصب روی بایسکل", tone: "blue" },
  sold: { label: "فروخته شده", tone: "slate" },
  in_service: { label: "در ترمیم", tone: "amber" },
  returned: { label: "مسترد شده", tone: "violet" },
  written_off: { label: "از رده خارج", tone: "red" },
};

export const CHEMISTRY: Record<string, string> = {
  lithium_ion: "لیتیم-آیون",
  lifepo4: "لیتیم فسفات (LiFePO4)",
  lead_acid: "سربی-اسیدی",
  graphene: "گرافین",
  other: "سایر",
};

export const SALE_STATUS: Record<string, Label> = {
  completed: { label: "تکمیل شده", tone: "green" },
  voided: { label: "باطل شده", tone: "red" },
};

export const PAYMENT_STATUS: Record<string, Label> = {
  valid: { label: "معتبر", tone: "green" },
  voided: { label: "باطل شده", tone: "red" },
};

export const PAYMENT_METHODS: Record<string, string> = {
  cash: "نقد",
  bank: "بانک",
  hawala: "حواله",
  mobile: "پول موبایلی",
  card: "کارت",
  other: "سایر",
};

export const WARRANTY_STATUS: Record<string, Label> = {
  active: { label: "فعال", tone: "green" },
  expired: { label: "ختم شده", tone: "slate" },
  void: { label: "باطل", tone: "red" },
};

export const SERVICE_STATUS: Record<string, Label> = {
  received: { label: "دریافت شده", tone: "blue" },
  diagnosing: { label: "در حال بررسی", tone: "violet" },
  in_progress: { label: "در حال ترمیم", tone: "amber" },
  waiting_parts: { label: "منتظر پرزه", tone: "amber" },
  ready: { label: "آماده تحویل", tone: "green" },
  delivered: { label: "تحویل داده شده", tone: "slate" },
  cancelled: { label: "لغو شده", tone: "red" },
};

export const ITEM_TYPES: Record<string, string> = {
  bicycle: "بایسکل برقی",
  battery: "بتری",
  product: "پرزه / لوازم",
  service: "خدمات",
};

export const STOCK_REASONS: Record<string, string> = {
  purchase: "خرید",
  sale: "فروش",
  sale_void: "ابطال فروش",
  adjustment: "اصلاح موجودی",
  service: "استفاده در ترمیم",
  return: "مسترد",
  damage: "خرابی",
  opening: "موجودی اولیه",
};

export const ROLES: Record<string, string> = {
  admin: "مدیر",
  sales: "فروشنده",
  technician: "تخنیکار",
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
  bicycles: "بایسکل",
  batteries: "بتری",
  products: "جنس",
  stock_movements: "تغییر موجودی",
  sales: "فاکتور فروش",
  sale_items: "قلم فاکتور",
  payments: "پرداخت",
  warranties: "گرانتی",
  service_orders: "سفارش سرویس",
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
  "bicycles.created": "ثبت بایسکل",
  "bicycles.updated": "ویرایش بایسکل",
  "batteries.created": "ثبت بتری",
  "batteries.updated": "ویرایش بتری",
  "products.created": "ثبت جنس",
  "products.updated": "ویرایش جنس",
  "products.stock_adjusted": "تغییر موجودی",
  "sales.created": "ثبت فاکتور",
  "sales.voided": "ابطال فاکتور",
  "payments.created": "ثبت پرداخت",
  "payments.voided": "ابطال پرداخت",
  "warranties.voided": "ابطال گرانتی",
  "service.created": "ثبت سفارش سرویس",
  "service.updated": "ویرایش سفارش سرویس",
  "sync.conflict_resolved": "حل تعارض همگام‌سازی",
  "sync.server_restore_recovered": "ارسال دوباره اطلاعات پس از بازیابی سرور",
  "device.registered": "اتصال به پایگاه داده آنلاین",
  "backup.created": "تهیه نسخه پشتیبان",
  "backup.restored": "بازیابی نسخه پشتیبان",
  "setup.store_created": "راه‌اندازی فروشگاه",
};
