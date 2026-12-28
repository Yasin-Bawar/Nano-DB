//! The screens this application has, in the order the sidebar shows them.
//!
//! One list, used twice: the sidebar renders it, and the administration page
//! shows the same thing as a map of the application. Two lists would drift,
//! and the one that drifted would be the map -- the sidebar is looked at all
//! day and the map is not.

import { ArrowLeftRight, BarChart3, BatteryCharging, Bike, Boxes, Calculator, ClipboardList, Factory, FileText, HandCoins, LayoutDashboard, Package, Receipt, RefreshCw, ScrollText, Settings, ShoppingBag, ShoppingCart, Tags, Truck, UserCog, Users, Wrench } from "lucide-react";
import type { Permission } from "../lib/permissions";

export type NavItem = { to: string; label: string; icon: React.ElementType; perm?: Permission; end?: boolean };

export type NavGroup = { title?: string; items: NavItem[] };

export /**
 * One window for the whole business, so the sidebar carries both halves.
 *
 * Twenty-eight screens will not sit in a flat list legibly, so everything but
 * the daily work is behind a heading that folds away. The first group has no
 * title and never folds: those are the screens someone opens all day.
 */
const NAV: NavGroup[] = [
  {
    items: [
      { to: "/", label: "فاکتور جدید", icon: Receipt, perm: "sales.create", end: true },
      { to: "/invoices", label: "فاکتورها", icon: FileText, perm: "sales.view" },
      { to: "/customers", label: "مشتریان", icon: Users, perm: "customers.view" },
      { to: "/dashboard", label: "داشبورد", icon: LayoutDashboard },
    ],
  },
  {
    title: "تعمیرات",
    items: [
      { to: "/repairs/motorcycle", label: "تعمیر موترسایکل", icon: Bike, perm: "repairs.view" },
      { to: "/repairs/battery", label: "تعمیر باتری", icon: BatteryCharging, perm: "repairs.view" },
    ],
  },
  {
    title: "گدام",
    items: [
      { to: "/stock", label: "موجودی", icon: Boxes, perm: "stock.view" },
      { to: "/movements", label: "حرکات انبار", icon: ArrowLeftRight, perm: "stock.view" },
      { to: "/production", label: "تولید روزانه", icon: Factory, perm: "stock.view" },
      { to: "/transfers", label: "ارسال به فروشگاه", icon: Truck, perm: "stock.view" },
      { to: "/counts", label: "شمارش انبار", icon: ClipboardList, perm: "stock.count" },
    ],
  },
  {
    // The motorcycles arrive from China in pieces, so parts for building and
    // parts for selling are two catalogs over one list.
    title: "کتلاگ پرزه",
    items: [
      { to: "/parts", label: "قطعات فروشگاه", icon: Package, perm: "parts.view" },
      { to: "/assembly-parts", label: "قطعات مونتاژ", icon: Wrench, perm: "parts.view" },
      { to: "/motorcycles", label: "موترسایکل‌ها", icon: Bike, perm: "parts.view" },
      { to: "/catalog", label: "دسته‌بندی و برند", icon: Tags, perm: "parts.view" },
    ],
  },
  {
    title: "فروش و خرید پرزه",
    items: [
      { to: "/parts-sales", label: "فروش پرزه", icon: ShoppingBag, perm: "parts_sales.view" },
      { to: "/purchases", label: "خرید و رسید", icon: ShoppingCart, perm: "purchasing.view" },
      { to: "/suppliers", label: "تأمین‌کنندگان", icon: Truck, perm: "purchasing.view" },
    ],
  },
  {
    title: "حساب و پول",
    items: [
      { to: "/payments", label: "دریافت و پرداخت", icon: HandCoins, perm: "payments.view" },
      { to: "/expenses", label: "مصارف", icon: Receipt, perm: "expenses.view" },
      { to: "/accounting", label: "حسابداری", icon: Calculator, perm: "accounting.view" },
    ],
  },
  {
    title: "گزارش‌ها",
    items: [
      { to: "/reports", label: "گزارش فروش", icon: BarChart3, perm: "reports.view" },
      { to: "/stock-reports", label: "گزارش گدام", icon: BarChart3, perm: "stock_reports.view" },
      { to: "/stock-dashboard", label: "داشبورد گدام", icon: LayoutDashboard, perm: "stock.view" },
    ],
  },
  {
    title: "مدیریت",
    items: [
      { to: "/users", label: "کاربران و دسترسی", icon: UserCog, perm: "users.manage" },
      { to: "/audit", label: "گزارش رویدادها", icon: ScrollText, perm: "audit.view" },
      { to: "/sync", label: "همگام‌سازی", icon: RefreshCw },
      { to: "/settings", label: "تنظیمات", icon: Settings },
    ],
  },
];
