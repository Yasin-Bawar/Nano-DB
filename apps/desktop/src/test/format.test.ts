import { describe, expect, it } from "vitest";
import { toGregorian, toJalali, jalaliMonthLength } from "../lib/jalali";
import { addDaysIso, addMonthsIso, afnFromUsd, enDigits, faDigits, formatDate, formatMoney, formatNumber, formatUsd, isoToJalali, jalaliToIso, parseAmount, totalAfn, usdFromAfn } from "../lib/format";

describe("Solar Hijri calendar", () => {
  it("converts Nowruz correctly", () => {
    expect(toJalali(2026, 3, 21)).toEqual({ jy: 1405, jm: 1, jd: 1 });
    expect(toJalali(2025, 3, 21)).toEqual({ jy: 1404, jm: 1, jd: 1 });
    expect(toGregorian(1405, 1, 1)).toEqual({ gy: 2026, gm: 3, gd: 21 });
  });

  it("round-trips every day of a year", () => {
    let iso = "2026-01-01";
    for (let i = 0; i < 400; i++) {
      const { jy, jm, jd } = isoToJalali(iso);
      expect(jalaliToIso(jy, jm, jd)).toBe(iso);
      iso = addDaysIso(iso, 1);
    }
  });

  it("knows month lengths", () => {
    expect(jalaliMonthLength(1404, 1)).toBe(31);
    expect(jalaliMonthLength(1404, 7)).toBe(30);
    expect(jalaliMonthLength(1403, 12)).toBe(30); // 1403 is a leap year
    expect(jalaliMonthLength(1404, 12)).toBe(29);
  });

  it("formats dates with Dari month names", () => {
    expect(formatDate("2026-03-21")).toBe("۱ حمل ۱۴۰۵");
    expect(formatDate("2026-12-05")).toBe("۱۴ قوس ۱۴۰۵");
    expect(formatDate(null)).toBe("—");
  });
});

describe("numbers and money", () => {
  it("converts digits both ways", () => {
    expect(faDigits("0123456789")).toBe("۰۱۲۳۴۵۶۷۸۹");
    expect(enDigits("۰۱۲۳۴۵۶۷۸۹")).toBe("0123456789");
    expect(enDigits("٠١٢٣")).toBe("0123"); // Arabic-Indic digits too
  });

  it("formats Afghani amounts", () => {
    expect(formatNumber(60000)).toBe("۶۰٬۰۰۰");
    expect(formatMoney(1250000)).toBe("۱٬۲۵۰٬۰۰۰ ؋");
    expect(formatNumber(-500)).toBe("−۵۰۰");
    expect(formatMoney(null)).toBe("—");
  });

  it("parses typed amounts in any digit style", () => {
    expect(parseAmount("۶۰٬۰۰۰")).toBe(60000);
    expect(parseAmount("60,000")).toBe(60000);
    expect(parseAmount(" 1500 ")).toBe(1500);
    expect(parseAmount("")).toBeNull();
    expect(parseAmount("12a")).toBeNull();
    expect(parseAmount("1.5")).toBeNull(); // Afghani amounts are whole numbers
  });
});

describe("warranty and free-service windows", () => {
  // Must agree with `nano_core::util::add_months`, because the form previews the
  // expiry date the server will compute and store.
  it("adds months and clamps the day to the month's length", () => {
    expect(addMonthsIso("2026-01-31", 1)).toBe("2026-02-28");
    expect(addMonthsIso("2024-01-31", 1)).toBe("2024-02-29"); // leap year
    expect(addMonthsIso("2026-11-15", 14)).toBe("2028-01-15");
    expect(addMonthsIso("2026-03-10", 0)).toBe("2026-03-10");
    expect(addMonthsIso("2026-06-15", 12)).toBe("2027-06-15");
    expect(addMonthsIso("2026-12-31", 1)).toBe("2027-01-31");
  });
});

describe("the two currencies on an invoice", () => {
  it("formats dollars with cents, and only when there are any", () => {
    expect(formatUsd(1200)).toBe("۱٬۲۰۰ $");
    expect(formatUsd(1200.5)).toBe("۱٬۲۰۰٫۵۰ $");
    expect(formatUsd(0.75)).toBe("۰٫۷۵ $");
    expect(formatUsd(null)).toBe("—");
  });

  it("converts at the day's rate, rounding afghani to whole numbers", () => {
    expect(afnFromUsd(1200, 70)).toBe(84000);
    expect(afnFromUsd(10, 70.5)).toBe(705);
    expect(afnFromUsd(1, 70.4)).toBe(70); // afghani are whole
    expect(usdFromAfn(84000, 70)).toBe(1200);
    expect(usdFromAfn(100, 70)).toBe(1.43); // dollars keep two decimals
  });

  it("treats a missing or nonsense rate as no conversion", () => {
    expect(afnFromUsd(1200, null)).toBeNull();
    expect(afnFromUsd(1200, 0)).toBeNull();
    expect(usdFromAfn(84000, -1)).toBeNull();
    expect(afnFromUsd(null, 70)).toBeNull();
  });

  it("totals what the customer actually handed over", () => {
    expect(totalAfn(5000, 1000, 70)).toBe(75000);
    expect(totalAfn(5000, null, 70)).toBe(5000);
    // Without a rate the dollars cannot be added, so only the afghani count.
    expect(totalAfn(5000, 1000, null)).toBe(5000);
    expect(totalAfn(null, null, null)).toBe(0);
  });
});
