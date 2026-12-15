export type Tone = "green" | "amber" | "red" | "slate" | "blue" | "violet";

type Label = { label: string; tone: Tone };

/// Kinds of stock document. One document is one thing a person did at the
/// store house; its lines are the ledger rows it produced.
export const DOC_KINDS: Record<string, Label> = {
  receipt: { label: "رسید از تأمین‌کننده", tone: "green" },
  dispatch: { label: "ارسال به فروشگاه", tone: "blue" },
  return_to_warehouse: { label: "برگشت از فروشگاه", tone: "violet" },
  purchase_return: { label: "برگشت به تأمین‌کننده", tone: "amber" },
  adjustment: { label: "تصحیح موجودی", tone: "amber" },
  damage: { label: "ضایعات", tone: "red" },
  loss: { label: "مفقودی", tone: "red" },
  count: { label: "تصحیح پس از شمارش", tone: "slate" },
  production: { label: "تولید روزانه", tone: "violet" },
  sale: { label: "فروش پرزه", tone: "green" },
  transfer: { label: "انتقال بین انبارها", tone: "slate" },
  opening: { label: "موجودی اولیه", tone: "slate" },
};

export const LOCATION_KINDS: Record<string, string> = {
  warehouse: "انبار مرکزی",
  assembly: "گدام مونتاژ",
  shop: "فروشگاه",
};

/// What a catalog row is. A finished motorcycle is stock like a part is.
export const ITEM_KINDS: Record<string, string> = {
  part: "پرزه",
  motorcycle: "موترسایکل",
};

/// What a part is for. `both` belongs to either screen.
export const PART_PURPOSES: Record<string, string> = {
  assembly: "مونتاژ موترسایکل",
  shop: "فروش و ترمیم",
  both: "هر دو",
};

/// A request to send goods to the shop waits for the owner.
export const REQUEST_STATUS: Record<string, Label> = {
  pending: { label: "در انتظار تأیید مالک", tone: "amber" },
  approved: { label: "تأیید شده — آماده ارسال", tone: "blue" },
  rejected: { label: "رد شده", tone: "red" },
  posted: { label: "ارسال شد", tone: "green" },
};

/// Which of a part's two prices the customer was asked.
export const PRICE_MODES: Record<string, string> = {
  retail: "پرچون",
  wholesale: "عمده",
};

/// What kind of buyer a customer is. Decides the price the sale screen offers.
export const CUSTOMER_KINDS: Record<string, string> = {
  retail: "پرچون",
  wholesale: "عمده",
};

/// How money changed hands. `credit` means it did not.
export const PAYMENT_METHODS: Record<string, string> = {
  cash: "نقد",
  bank: "بانک",
  hawala: "حواله",
  credit: "نسیه",
};

export const PAYMENT_DIRECTIONS: Record<string, Label> = {
  in: { label: "دریافت از مشتری", tone: "green" },
  out: { label: "پرداخت به تأمین‌کننده", tone: "amber" },
};

export const PAYMENT_PARTIES: Record<string, string> = {
  customer: "مشتری",
  supplier: "تأمین‌کننده",
};

/// What the money was spent on.
export const EXPENSE_CATEGORIES: Record<string, string> = {
  rent: "کرایه",
  power: "برق",
  wages: "معاش کارگران",
  transport: "ترانسپورت",
  repairs: "ترمیم و نگهداری",
  tools: "ابزار",
  tax: "مالیه",
  marketing: "تبلیغات",
  other: "متفرقه",
};

export const UNITS: Record<string, string> = {
  piece: "عدد",
  pack: "بسته",
  set: "سیت",
  pair: "جوره",
  meter: "متر",
  litre: "لیتر",
  kg: "کیلوگرام",
};

export const PURCHASE_STATUS: Record<string, Label> = {
  draft: { label: "پیش‌نویس", tone: "slate" },
  open: { label: "در انتظار رسید", tone: "amber" },
  partial: { label: "رسید جزئی", tone: "blue" },
  closed: { label: "تکمیل شده", tone: "green" },
  cancelled: { label: "لغو شده", tone: "red" },
};

export const COUNT_STATUS: Record<string, Label> = {
  open: { label: "در جریان", tone: "amber" },
  posted: { label: "ثبت شده", tone: "green" },
  cancelled: { label: "لغو شده", tone: "slate" },
};

/// Derived from the balance and the part's minimum stock level.
export const STOCK_STATE: Record<string, Label> = {
  ok: { label: "کافی", tone: "green" },
  low: { label: "کم", tone: "amber" },
  out: { label: "تمام شده", tone: "red" },
};

export const ATTACHMENT_KINDS: Record<string, string> = {
  part_photo: "عکس قطعه",
};

export const ROLES: Record<string, string> = {
  admin: "مدیر",
  warehouse: "انباردار",
  counter: "فروشنده پرزه",
};

export const SYNC_STATE: Record<string, Label> = {
  synced: { label: "همگام", tone: "green" },
  pending: { label: "در انتظار ارسال", tone: "amber" },
  conflict: { label: "تعارض", tone: "red" },
  discarded: { label: "کنار گذاشته شده", tone: "slate" },
};

export const ENTITY_LABELS: Record<string, string> = {
  customers: "مشتری",
  expenses: "مصرف",
  payments: "پرداخت",
  transfer_requests: "درخواست ارسال",
  transfer_request_items: "قلم درخواست",
  sales: "فروش پرزه",
  sale_items: "قلم فروش",
  users: "کاربر",
  settings: "تنظیمات",
  attachments: "تصویر",
  audit_logs: "گزارش رویداد",
  categories: "دسته‌بندی",
  brands: "برند",
  parts: "قطعه",
  part_barcodes: "بارکد قطعه",
  locations: "محل نگهداری",
  suppliers: "تأمین‌کننده",
  purchases: "خرید",
  purchase_items: "قلم خرید",
  stock_docs: "سند انبار",
  stock_movements: "حرکت انبار",
  stock_counts: "شمارش انبار",
  stock_count_items: "قلم شمارش",
};

export const AUDIT_ACTIONS: Record<string, string> = {
  "auth.login": "ورود به سیستم",
  "auth.logout": "خروج از سیستم",
  "auth.login_failed": "تلاش ناموفق ورود",
  "auth.password_changed": "تغییر رمز عبور",
  "settings.updated": "تغییر تنظیمات",
  "parts.created": "ثبت قطعه",
  "parts.updated": "ویرایش قطعه",
  "parts.deleted": "حذف قطعه",
  "categories.saved": "ثبت دسته‌بندی",
  "brands.saved": "ثبت برند",
  "locations.saved": "ثبت محل نگهداری",
  "suppliers.saved": "ثبت تأمین‌کننده",
  "stock.received": "ثبت رسید",
  "stock.dispatched": "ارسال به فروشگاه",
  "stock.returned": "برگشت از فروشگاه",
  "stock.adjusted": "تصحیح موجودی",
  "production.recorded": "ثبت گزارش تولید روزانه",
  "transfers.requested": "درخواست ارسال به فروشگاه",
  "transfers.approved": "تأیید ارسال به فروشگاه",
  "transfers.rejected": "رد درخواست ارسال",
  "transfers.posted": "ارسال پس از تأیید",
  "parts_sales.created": "فروش پرزه",
  "customers.created": "ثبت مشتری",
  "customers.updated": "ویرایش مشتری",
  "customers.deleted": "حذف مشتری",
  "expenses.saved": "ثبت مصرف",
  "expenses.deleted": "حذف مصرف",
  "payments.received": "دریافت از مشتری",
  "payments.paid": "پرداخت به تأمین‌کننده",
  "payments.reversed": "برگشت پرداخت",
  "users.saved": "ثبت کاربر",
  "users.password_reset": "تغییر رمز کاربر",
  "purchases.created": "ثبت خرید",
  "purchases.updated": "ویرایش خرید",
  "purchases.received": "ثبت رسید خرید",
  "counts.created": "شروع شمارش انبار",
  "counts.posted": "ثبت نتیجه شمارش",
  "attachments.saved": "ثبت تصویر",
  "attachments.deleted": "حذف تصویر",
  "sync.conflict_resolved": "حل تعارض همگام‌سازی",
  "sync.server_restore_recovered": "ارسال دوباره اطلاعات پس از بازیابی سرور",
  "device.registered": "اتصال به سرور مرکزی",
  "backup.created": "تهیه نسخه پشتیبان",
  "backup.restored": "بازیابی نسخه پشتیبان",
  "setup.store_created": "راه‌اندازی انبار",
};
