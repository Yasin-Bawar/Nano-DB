import { describe, expect, it } from "vitest";
import { toGregorian, toJalali, jalaliMonthLength } from "../lib/jalali";
import { addDaysIso, enDigits, faDigits, formatDate, formatMoney, formatNumber, isoToJalali, jalaliToIso, parseAmount } from "../lib/format";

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
