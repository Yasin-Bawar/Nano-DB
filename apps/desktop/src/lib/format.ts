import { DARI_MONTHS, toGregorian, toJalali } from "./jalali";

const FA_DIGITS = "۰۱۲۳۴۵۶۷۸۹";

export function faDigits(input: string | number | null | undefined): string {
  if (input === null || input === undefined) return "";
  return String(input).replace(/\d/g, (d) => FA_DIGITS[Number(d)]);
}

/** Convert Persian/Arabic-Indic digits to ASCII (for inputs). */
export function enDigits(input: string): string {
  return input
    .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 0x06f0))
    .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x0660));
}

export function formatNumber(n: number | null | undefined): string {
  if (n === null || n === undefined || Number.isNaN(n)) return "—";
  const s = Math.abs(Math.round(n))
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, "٬");
  return (n < 0 ? "−" : "") + faDigits(s);
}

/** Money in Afghani, e.g. "۶۰٬۰۰۰ ؋". */
export function formatMoney(n: number | null | undefined, unit = "؋"): string {
  if (n === null || n === undefined) return "—";
  return `${formatNumber(n)} ${unit}`;
}

/** Parse a user-typed amount ("۶۰٬۰۰۰", "60,000") into an integer. */
export function parseAmount(input: string): number | null {
  const cleaned = enDigits(input).replace(/[٬,\s]/g, "").trim();
  if (cleaned === "") return null;
  if (!/^-?\d+$/.test(cleaned)) return null;
  return Number(cleaned);
}

/** "۳۰۰٫۵۰ $" — dollars keep their cents, unlike whole Afghani. */
export function formatUsd(n: number | null | undefined): string {
  if (n === null || n === undefined || Number.isNaN(n)) return "—";
  const fixed = Math.round(n * 100) / 100;
  const [whole, cents] = fixed.toFixed(2).split(".");
  const grouped = faDigits(Number(whole).toLocaleString("en-US").replace(/,/g, "٬"));
  return `${grouped}${cents === "00" ? "" : "٫" + faDigits(cents)} $`;
}

/**
 * The day's rate, in Afghani per one dollar, converting either way.
 *
 * The shop takes part of a price in dollars and part in Afghani, so the
 * invoice records both plus the rate, and the total is whatever the two come
 * to once the dollars are converted. Afghani are whole, so the conversion
 * rounds; dollars keep two decimals.
 */
export function afnFromUsd(usd: number | null | undefined, rate: number | null | undefined): number | null {
  if (!usd || !rate || rate <= 0) return null;
  return Math.round(usd * rate);
}

export function usdFromAfn(afn: number | null | undefined, rate: number | null | undefined): number | null {
  if (!afn || !rate || rate <= 0) return null;
  return Math.round((afn / rate) * 100) / 100;
}

/** Everything the customer handed over, expressed in Afghani. */
export function totalAfn(afn: number | null | undefined, usd: number | null | undefined, rate: number | null | undefined): number {
  return (afn ?? 0) + (afnFromUsd(usd, rate) ?? 0);
}

export function todayIso(): string {
  const d = new Date();
  return isoFromParts(d.getFullYear(), d.getMonth() + 1, d.getDate());
}

export function isoFromParts(y: number, m: number, d: number) {
  return `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
}

export function addDaysIso(iso: string, days: number) {
  const [y, m, d] = iso.split("-").map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d + days));
  return isoFromParts(dt.getUTCFullYear(), dt.getUTCMonth() + 1, dt.getUTCDate());
}

/**
 * Add calendar months, clamping the day to the month's length. Mirrors
 * `nano_core::util::add_months` so the expiry dates the invoice form previews
 * are the same ones the server will store.
 */
export function addMonthsIso(iso: string, months: number): string {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  const total = y * 12 + (m - 1) + months;
  const ny = Math.floor(total / 12);
  const nm = total - ny * 12 + 1;
  const lastDay = new Date(Date.UTC(ny, nm, 0)).getUTCDate();
  return isoFromParts(ny, nm, Math.min(d, lastDay));
}

/** Gregorian ISO date -> Solar Hijri parts. */
export function isoToJalali(iso: string) {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  return toJalali(y, m, d);
}

export function jalaliToIso(jy: number, jm: number, jd: number) {
  const g = toGregorian(jy, jm, jd);
  return isoFromParts(g.gy, g.gm, g.gd);
}

/** "۱۵ حمل ۱۴۰۵" */
export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  try {
    const { jy, jm, jd } = isoToJalali(iso);
    return `${faDigits(jd)} ${DARI_MONTHS[jm - 1]} ${faDigits(jy)}`;
  } catch {
    return iso;
  }
}

/** "۱۴۰۵/۰۱/۱۵" */
export function formatDateShort(iso: string | null | undefined): string {
  if (!iso) return "—";
  try {
    const { jy, jm, jd } = isoToJalali(iso);
    return faDigits(`${jy}/${String(jm).padStart(2, "0")}/${String(jd).padStart(2, "0")}`);
  } catch {
    return iso;
  }
}

/** Timestamp in local time: "۱۵ حمل ۱۴۰۵، ۱۴:۳۰" */
export function formatDateTime(ts: string | null | undefined): string {
  if (!ts) return "—";
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts;
  const iso = isoFromParts(d.getFullYear(), d.getMonth() + 1, d.getDate());
  const time = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return `${formatDate(iso)}، ${faDigits(time)}`;
}

export function relativeTime(ts: string | null | undefined): string {
  if (!ts) return "هرگز";
  const diff = (Date.now() - new Date(ts).getTime()) / 1000;
  if (diff < 60) return "همین حالا";
  if (diff < 3600) return `${faDigits(Math.floor(diff / 60))} دقیقه پیش`;
  if (diff < 86400) return `${faDigits(Math.floor(diff / 3600))} ساعت پیش`;
  return formatDateTime(ts);
}

export function daysUntil(iso: string): number {
  const [y, m, d] = iso.split("-").map(Number);
  const target = Date.UTC(y, m - 1, d);
  const now = new Date();
  const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  return Math.round((target - today) / 86400000);
}

export function formatBytes(n: number) {
  if (n < 1024) return `${faDigits(n)} بایت`;
  if (n < 1024 * 1024) return `${faDigits((n / 1024).toFixed(1))} کیلوبایت`;
  return `${faDigits((n / 1024 / 1024).toFixed(1))} مگابایت`;
}
