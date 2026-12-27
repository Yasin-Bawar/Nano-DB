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

export const WARRANTY_STATE: Record<string, Label> = {
  active: { label: "گرانتی فعال", tone: "green" },
  expired: { label: "گرانتی ختم شده", tone: "slate" },
  none: { label: "بدون گرانتی", tone: "slate" },
};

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
  part_photo: "عکس قطعه",
};

export const ROLES: Record<string, string> = {
  admin: "مدیر",
  owner: "مالک",
  sales: "فروشنده",
  technician: "تخنیکار",
  battery_tech: "تخنیکار باتری",
  motorcycle_tech: "تخنیکار موترسایکل",
  warehouse: "انباردار",
  counter: "فروشنده پرزه",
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
  expenses: "مصرف",
  payments: "پرداخت",
  transfer_requests: "درخواست ارسال",
  transfer_request_items: "قلم درخواست",
  sales: "فروش پرزه",
  sale_items: "قلم فروش",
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
  "expenses.saved": "ثبت مصرف",
  "expenses.deleted": "حذف مصرف",
  "payments.received": "دریافت از مشتری",
  "payments.paid": "پرداخت به تأمین‌کننده",
  "payments.reversed": "برگشت پرداخت",
  "users.saved": "ثبت کاربر",
  "purchases.created": "ثبت خرید",
  "purchases.updated": "ویرایش خرید",
  "purchases.received": "ثبت رسید خرید",
  "counts.created": "شروع شمارش انبار",
  "counts.posted": "ثبت نتیجه شمارش",
};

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

export const ITEM_KINDS: Record<string, string> = {
  part: "پرزه",
  motorcycle: "موترسایکل",
};

export const PART_PURPOSES: Record<string, string> = {
  assembly: "مونتاژ موترسایکل",
  shop: "فروش و ترمیم",
  both: "هر دو",
};

export const REQUEST_STATUS: Record<string, Label> = {
  pending: { label: "در انتظار تأیید مالک", tone: "amber" },
  approved: { label: "تأیید شده — آماده ارسال", tone: "blue" },
  rejected: { label: "رد شده", tone: "red" },
  posted: { label: "ارسال شد", tone: "green" },
};

export const PRICE_MODES: Record<string, string> = {
  retail: "پرچون",
  wholesale: "عمده",
};

export const CUSTOMER_KINDS: Record<string, string> = {
  retail: "پرچون",
  wholesale: "عمده",
};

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

export const STOCK_STATE: Record<string, Label> = {
  ok: { label: "کافی", tone: "green" },
  low: { label: "کم", tone: "amber" },
  out: { label: "تمام شده", tone: "red" },
};
