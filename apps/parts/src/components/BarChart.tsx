import { useState } from "react";
import { formatDate, formatMoney, formatNumber } from "../lib/format";

export interface BarDatum {
  key: string;
  label: string;
  value: number;
  detail?: string;
}

/**
 * Single-series bar chart (one hue, no legend). Time flows right-to-left to
 * match the reading direction. Hovering a bar shows its exact value.
 */
export function BarChart({ data, height = 220, money = true }: { data: BarDatum[]; height?: number; money?: boolean }) {
  const [hover, setHover] = useState<number | null>(null);
  const max = Math.max(1, ...data.map((d) => d.value));
  const width = 720;
  const pad = { top: 16, bottom: 28, side: 8 };
  const plotH = height - pad.top - pad.bottom;
  const slot = (width - pad.side * 2) / Math.max(1, data.length);
  const barW = Math.max(6, Math.min(36, slot - 2 * 2 - slot * 0.35));
  const fmt = (v: number) => (money ? formatMoney(v) : formatNumber(v));
  const ticks = [0, 0.5, 1].map((t) => Math.round(max * t));
  return (
    <div className="relative">
      <svg viewBox={`0 0 ${width} ${height}`} className="w-full" role="img" aria-label="نمودار">
        {ticks.map((t) => {
          const y = pad.top + plotH - (t / max) * plotH;
          return <line key={t} x1={pad.side} x2={width - pad.side} y1={y} y2={y} stroke="#e2e8f0" strokeWidth={1} />;
        })}
        {data.map((d, i) => {
          // Right-to-left: first (oldest) item on the right.
          const cx = width - pad.side - slot * (i + 0.5);
          const h = d.value > 0 ? Math.max(2, (d.value / max) * plotH) : 0;
          const y = pad.top + plotH - h;
          const r = Math.min(4, barW / 2, h);
          const path = h > 0
            ? `M${cx - barW / 2},${pad.top + plotH} V${y + r} Q${cx - barW / 2},${y} ${cx - barW / 2 + r},${y} H${cx + barW / 2 - r} Q${cx + barW / 2},${y} ${cx + barW / 2},${y + r} V${pad.top + plotH} Z`
            : "";
          return (
            <g key={d.key} onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)}>
              {/* Hit target taller and wider than the bar. */}
              <rect x={cx - slot / 2} y={pad.top} width={slot} height={plotH} fill="transparent" />
              {path && <path d={path} fill={hover === i ? "#047857" : "#059669"} />}
              {(data.length <= 16 || i % Math.ceil(data.length / 12) === 0) && (
                <text x={cx} y={height - 8} textAnchor="middle" fontSize={11} fill="#64748b">{d.label}</text>
              )}
            </g>
          );
        })}
        <line x1={pad.side} x2={width - pad.side} y1={pad.top + plotH} y2={pad.top + plotH} stroke="#cbd5e1" strokeWidth={1} />
      </svg>
      {hover !== null && data[hover] && (
        <div
          className="pointer-events-none absolute -translate-x-1/2 rounded-lg bg-ink px-3 py-2 text-xs text-white shadow-lg"
          style={{ left: `${((width - pad.side - slot * (hover + 0.5)) / width) * 100}%`, top: 0 }}
        >
          <div className="font-semibold">{fmt(data[hover].value)}</div>
          <div className="text-slate-300">{data[hover].detail ?? data[hover].label}</div>
        </div>
      )}
    </div>
  );
}

/** Fill missing days so the time axis is continuous. */
export function dailySeries(rows: { date: string; total: number; count?: number }[], fromIso: string, days: number): BarDatum[] {
  const map = new Map(rows.map((r) => [r.date, r]));
  const out: BarDatum[] = [];
  const [y, m, d] = fromIso.split("-").map(Number);
  for (let i = 0; i < days; i++) {
    const dt = new Date(Date.UTC(y, m - 1, d + i));
    const iso = dt.toISOString().slice(0, 10);
    const r = map.get(iso);
    const label = formatDate(iso).split(" ").slice(0, 2).join(" ");
    out.push({ key: iso, label, value: r?.total ?? 0, detail: `${formatDate(iso)} · ${formatNumber(r?.count ?? 0)} فاکتور` });
  }
  return out;
}
