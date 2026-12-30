import React, { useMemo, useState } from "react";
import { Info, SlidersHorizontal, TrendingUp } from "lucide-react";
import { Cell, Pie, PieChart, ResponsiveContainer, Tooltip } from "recharts";
import {
  DividendGrowthResult,
  GrowthBucketItem,
  HistoricalAnnualGrowthItem,
  PortfolioYearlyGrowthItem,
} from "../../types";
import { StockLogo } from "../ui/StockLogo";

interface DividendGrowthSectionProps {
  growth: DividendGrowthResult | null;
  formatCurrency: (val: number) => string;
  onEnrich?: () => void;
  enriching?: boolean;
}

const formatSignedPct = (val: number | null | undefined, suffix = "%"): string => {
  if (val === null || val === undefined || !Number.isFinite(val)) return "—";
  return `${val > 0 ? "+" : ""}${val.toFixed(2)}${suffix}`;
};

export const DividendGrowthSection: React.FC<DividendGrowthSectionProps> = ({
  growth,
  formatCurrency,
  onEnrich,
  enriching = false,
}) => {
  const [breakdownMode, setBreakdownMode] = useState<"5y" | "1y">("5y");
  const [selectedBucket, setSelectedBucket] = useState<string | null>(null);
  const [openInfo, setOpenInfo] = useState<"12m" | "5y" | null>(null);

  const g1y = growth?.dividend_growth_1y_percent ?? null;
  const g5y = growth?.dividend_growth_5y_percent ?? null;
  const count1y = growth?.growth_1y_assets_count ?? 0;
  const count5y = growth?.growth_5y_assets_count ?? 0;
  const yearlyGrowth: PortfolioYearlyGrowthItem[] =
    growth?.yearly_per_share_growth ?? [];

  const breakdown: GrowthBucketItem[] = useMemo(() => {
    const src =
      breakdownMode === "5y"
        ? growth?.assets_breakdown_5y
        : growth?.assets_breakdown_1y;
    return src ?? [];
  }, [breakdownMode, growth]);

  const totalAssets = useMemo(
    () => breakdown.reduce((sum, item) => sum + item.count, 0),
    [breakdown]
  );

  const activeBucketItem = useMemo(
    () => breakdown.find((b) => b.bucket === selectedBucket) ?? null,
    [breakdown, selectedBucket]
  );

  const maxYearlyAbs = useMemo(() => {
    let max = 5;
    for (const yr of yearlyGrowth) {
      if (yr.growth_percent !== null && yr.growth_percent !== undefined) {
        max = Math.max(max, Math.abs(yr.growth_percent));
      }
    }
    return max;
  }, [yearlyGrowth]);

  const hasPerAssetData =
    g1y !== null ||
    g5y !== null ||
    breakdown.length > 0 ||
    yearlyGrowth.length > 0;

  return (
    <div className="space-y-6">
      {/* Screenshot-aligned 12M & 5Y KPI Cards + Assets Breakdown Donut */}
      <div className="bg-white rounded-2xl p-6 border border-slate-200/80 shadow-sm space-y-5">
        <div className="pb-3 border-b border-slate-100 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <TrendingUp className="w-4 h-4 text-emerald-600" />
            <div>
              <h3 className="font-semibold text-base text-slate-900">
                Dividend Growth Overview (1Y &amp; 5Y)
              </h3>
              <p className="text-xs text-slate-500 mt-0.5">
                Income-weighted per-share dividend growth across your active holdings
              </p>
            </div>
          </div>
          {!hasPerAssetData && (
            onEnrich ? (
              <button
                type="button"
                onClick={onEnrich}
                disabled={enriching}
                className="text-[11px] font-semibold px-3 py-1.5 rounded-lg bg-amber-50 hover:bg-amber-100 border border-amber-200 text-amber-800 transition-colors cursor-pointer disabled:opacity-50"
              >
                {enriching
                  ? "Loading Yahoo 1Y & 5Y history..."
                  : "Load Yahoo 5Y History Now"}
              </button>
            ) : (
              <span className="text-[11px] font-medium px-2.5 py-1 rounded-lg bg-amber-50 border border-amber-200 text-amber-800">
                Run Sync Now to load Yahoo 5Y dividend history
              </span>
            )
          )}
        </div>

        {/* 12 Months & 5 Years KPI Strip */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div
            className="rounded-2xl p-5 text-white shadow-sm relative"
            style={{
              background: "linear-gradient(135deg, #0d6e6e 0%, #115e59 100%)",
            }}
          >
            <div className="flex items-center justify-center gap-1.5 text-sm font-medium text-teal-50">
              <span>Dividend Growth, Last 12 months</span>
              <button
                type="button"
                aria-label="About Last 12 months dividend growth"
                onClick={() => setOpenInfo((v) => (v === "12m" ? null : "12m"))}
                className="p-0.5 rounded-full hover:bg-white/15 transition-colors cursor-pointer"
              >
                <Info className="w-4 h-4 text-teal-100" />
              </button>
            </div>
            <div className="text-3xl font-bold text-center tracking-tight mt-2 tabular-nums">
              {formatSignedPct(g1y)}
            </div>
            <div className="text-xs text-teal-100/90 text-center mt-1.5">
              {count1y > 0
                ? `${count1y} asset${count1y === 1 ? "" : "s"} • Year-on-Year (YoY)`
                : "No 1Y payout comparison stored yet"}
            </div>
            {openInfo === "12m" && (
              <p className="mt-3 text-[11px] leading-relaxed bg-black/25 rounded-xl px-3 py-2 text-teal-50">
                Weighted by each holding&apos;s annual dividend income, comparing trailing 12-month payouts per share against the prior 12 months.
              </p>
            )}
          </div>

          <div
            className="rounded-2xl p-5 text-white shadow-sm relative"
            style={{
              background: "linear-gradient(135deg, #4b5563 0%, #374151 100%)",
            }}
          >
            <div className="flex items-center justify-center gap-1.5 text-sm font-medium text-slate-100">
              <span>Dividend Growth, Last 5 years</span>
              <button
                type="button"
                aria-label="About Last 5 years dividend growth"
                onClick={() => setOpenInfo((v) => (v === "5y" ? null : "5y"))}
                className="p-0.5 rounded-full hover:bg-white/15 transition-colors cursor-pointer"
              >
                <Info className="w-4 h-4 text-slate-200" />
              </button>
            </div>
            <div className="text-center mt-2 tabular-nums">
              <span className="text-3xl font-bold tracking-tight">
                {formatSignedPct(g5y)}
              </span>
              {g5y !== null && (
                <span className="text-base font-medium text-slate-200 ml-1.5">
                  per year
                </span>
              )}
            </div>
            <div className="text-xs text-slate-200/90 text-center mt-1.5">
              {count5y > 0
                ? `${count5y} asset${count5y === 1 ? "" : "s"} with full 5-year CAGR history`
                : "No full 5Y CAGR history stored yet"}
            </div>
            {openInfo === "5y" && (
              <p className="mt-3 text-[11px] leading-relaxed bg-black/25 rounded-xl px-3 py-2 text-slate-100">
                Annualized 5-year compound growth rate (CAGR) per share weighted across holdings with at least 5 full years of Yahoo dividend history.
              </p>
            )}
          </div>
        </div>

        {/* Assets Breakdown Donut + Interactive Bucket Legend */}
        <div className="rounded-2xl p-5 bg-slate-50/70 border border-slate-200/80 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h4 className="font-semibold text-base text-slate-900">
                Assets Breakdown
              </h4>
              <p className="text-xs text-slate-500 mt-0.5">
                {breakdownMode === "5y"
                  ? "By Dividend Growth per Year (5Y CAGR)"
                  : "By Year-on-Year Growth (Last 12 Months)"}
              </p>
            </div>
            <button
              type="button"
              onClick={() => {
                setBreakdownMode((m) => (m === "5y" ? "1y" : "5y"));
                setSelectedBucket(null);
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold text-white shadow-xs transition-opacity hover:opacity-90 cursor-pointer"
              style={{ backgroundColor: "#0f766e" }}
              title="Toggle 5-year CAGR vs Last 12 months breakdown"
            >
              <SlidersHorizontal className="w-3.5 h-3.5" />
              <span>{breakdownMode === "5y" ? "5Y / year" : "Last 12M YoY"}</span>
            </button>
          </div>

          {breakdown.length === 0 ? (
            <p className="text-xs text-slate-500 py-6 text-center">
              {breakdownMode === "5y"
                ? "Sync portfolio to populate 5-year annualized growth buckets (or switch to Last 12M)."
                : "Sync portfolio to populate 12-month growth buckets."}
            </p>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-12 gap-6 items-center">
              <div className="md:col-span-5 h-52 relative flex items-center justify-center">
                <ResponsiveContainer width="100%" height={208} minWidth={160}>
                  <PieChart>
                    <Pie
                      data={breakdown}
                      dataKey="count"
                      nameKey="bucket"
                      cx="50%"
                      cy="50%"
                      innerRadius={52}
                      outerRadius={82}
                      paddingAngle={2}
                      onClick={(entry: GrowthBucketItem) =>
                        setSelectedBucket((prev) =>
                          prev === entry.bucket ? null : entry.bucket
                        )
                      }
                    >
                      {breakdown.map((entry) => {
                        const dimmed =
                          selectedBucket !== null &&
                          selectedBucket !== entry.bucket;
                        return (
                          <Cell
                            key={entry.bucket}
                            fill={entry.color}
                            opacity={dimmed ? 0.35 : 1}
                            stroke="transparent"
                            style={{ cursor: "pointer" }}
                          />
                        );
                      })}
                    </Pie>
                    <Tooltip
                      formatter={(value: unknown, _name: unknown, props: any) => [
                        `${value} asset${Number(value) === 1 ? "" : "s"} (${props?.payload?.percentage ?? 0}%)`,
                        props?.payload?.bucket ?? "",
                      ]}
                    />
                  </PieChart>
                </ResponsiveContainer>
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
                  <span className="text-lg font-bold text-slate-900 leading-tight">
                    {activeBucketItem ? activeBucketItem.count : totalAssets}
                  </span>
                  <span className="text-[11px] font-medium text-slate-500">
                    {activeBucketItem ? activeBucketItem.bucket : "Assets"}
                  </span>
                </div>
              </div>

              <div className="md:col-span-7 space-y-2">
                {breakdown.map((item) => {
                  const isActive = selectedBucket === item.bucket;
                  return (
                    <button
                      key={item.bucket}
                      type="button"
                      onClick={() =>
                        setSelectedBucket((prev) =>
                          prev === item.bucket ? null : item.bucket
                        )
                      }
                      className={`w-full flex items-center justify-between px-3.5 py-2 rounded-xl border text-left transition-colors cursor-pointer ${
                        isActive
                          ? "bg-white border-teal-500 ring-1 ring-teal-500/30"
                          : "bg-white/70 border-slate-200/80 hover:bg-white"
                      }`}
                    >
                      <div className="flex items-center gap-2.5">
                        <span
                          className="w-3 h-3 rounded-xs shrink-0"
                          style={{ backgroundColor: item.color }}
                        />
                        <span className="text-sm font-semibold text-slate-900">
                          {item.count}, {item.bucket}
                        </span>
                      </div>
                      <span className="text-xs font-medium text-slate-500 tabular-nums">
                        {item.percentage.toFixed(1)}%
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {activeBucketItem && activeBucketItem.assets.length > 0 && (
            <div className="pt-3 border-t border-slate-200/80 space-y-2">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-slate-700">
                  {activeBucketItem.bucket} ({activeBucketItem.count} holding
                  {activeBucketItem.count === 1 ? "" : "s"})
                </span>
                <button
                  type="button"
                  onClick={() => setSelectedBucket(null)}
                  className="text-[11px] font-medium text-emerald-600 hover:underline cursor-pointer"
                >
                  Show all
                </button>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                {activeBucketItem.assets.map((asset) => (
                  <div
                    key={asset.ticker}
                    className="flex items-center justify-between px-3 py-2 rounded-xl bg-white border border-slate-200/80"
                  >
                    <div className="flex items-center gap-2 min-w-0">
                      <StockLogo ticker={asset.ticker} size="sm" />
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-slate-900 truncate">
                          {asset.ticker}
                        </div>
                        <div className="text-[11px] text-slate-500 truncate">
                          {asset.name}
                        </div>
                      </div>
                    </div>
                    <div className="text-right shrink-0 ml-2">
                      <div
                        className={`text-xs font-bold tabular-nums ${
                          asset.growth_percent >= 0
                            ? "text-emerald-600"
                            : "text-rose-600"
                        }`}
                      >
                        {formatSignedPct(asset.growth_percent)}
                      </div>
                      <div className="text-[10px] text-slate-500 tabular-nums">
                        {formatCurrency(asset.annual_dividend)}/yr
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Year-on-Year Breakdown (Year 1..5 trailing YoY) */}
      {yearlyGrowth.length > 0 && (
        <div className="bg-white rounded-2xl p-6 border border-slate-200/80 shadow-sm space-y-4">
          <div className="pb-3 border-b border-slate-100 flex items-center justify-between">
            <div>
              <h3 className="font-semibold text-base text-slate-900">
                Dividend Growth by Year (Year-on-Year)
              </h3>
              <p className="text-xs text-slate-500 mt-0.5">
                Income-weighted year-over-year (YoY) per-share dividend growth across the last 5 years
              </p>
            </div>
            {g5y !== null && (
              <span className="text-xs font-semibold px-3 py-1 bg-teal-50 border border-teal-200 rounded-xl text-teal-800">
                5Y Avg: {formatSignedPct(g5y, "%/yr")}
              </span>
            )}
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3">
            {yearlyGrowth.map((yr) => {
              const pct = yr.growth_percent ?? 0;
              const widthPct = Math.min(
                100,
                Math.max(8, (Math.abs(pct) / maxYearlyAbs) * 100)
              );
              const isPos = pct >= 0;
              const endYear = yr.period_end ? yr.period_end.slice(0, 4) : "";
              return (
                <div
                  key={yr.years_ago}
                  className="p-4 bg-slate-50/70 border border-slate-200/80 rounded-xl space-y-2"
                >
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-semibold text-slate-900">
                      {endYear ? `${endYear} · ${yr.year_label}` : yr.year_label}
                    </span>
                    <span className="text-[10px] font-medium text-slate-500">
                      {yr.asset_count} assets
                    </span>
                  </div>
                  <div
                    className={`text-xl font-bold tabular-nums ${
                      yr.growth_percent === null ||
                      yr.growth_percent === undefined
                        ? "text-slate-400"
                        : isPos
                        ? "text-emerald-600"
                        : "text-rose-600"
                    }`}
                  >
                    {formatSignedPct(yr.growth_percent, "% YoY")}
                  </div>
                  <div className="w-full h-1.5 rounded-full bg-slate-200 overflow-hidden">
                    <div
                      className="h-full rounded-full"
                      style={{
                        width: `${widthPct}%`,
                        backgroundColor: isPos ? "#1f8a8c" : "#e11d48",
                      }}
                    />
                  </div>
                  {yr.period_start && yr.period_end && (
                    <span className="block text-[10px] text-slate-500">
                      {yr.period_start.slice(0, 7)} → {yr.period_end.slice(0, 7)}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* Existing Historical Received Cash Flows (Calendar Years) */}
      {growth && growth.years.length > 0 && (
        <div className="bg-white rounded-2xl p-6 border border-slate-200/80 shadow-sm space-y-4">
          <div className="pb-3 border-b border-slate-100 flex items-center justify-between">
            <div>
              <h3 className="font-semibold text-base text-slate-900">
                Realized Cash Dividends by Calendar Year
              </h3>
              <p className="text-xs text-slate-500 mt-0.5">
                Actual received dividend cash flows in Trading 212
              </p>
            </div>
            {growth.cagr_percent !== null &&
              growth.cagr_percent !== undefined && (
                <span className="text-xs font-semibold px-3 py-1 bg-emerald-50 border border-emerald-200 rounded-xl text-emerald-800">
                  CAGR: {growth.cagr_percent > 0 ? "+" : ""}
                  {growth.cagr_percent}%
                </span>
              )}
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            {growth.years.map((yr: HistoricalAnnualGrowthItem) => (
              <div
                key={yr.year}
                className="p-4 bg-slate-50/70 border border-slate-200/80 rounded-xl"
              >
                <span className="text-[10px] font-medium text-slate-400 uppercase tracking-wider block">
                  {yr.year}
                </span>
                <span className="text-xl font-bold text-slate-900 mt-0.5 block">
                  {formatCurrency(yr.received_amount)}
                </span>
                {yr.growth_rate_percent !== null &&
                  yr.growth_rate_percent !== undefined && (
                    <span
                      className={`block text-[11px] font-medium mt-1 ${
                        yr.growth_rate_percent >= 0
                          ? "text-emerald-600"
                          : "text-rose-600"
                      }`}
                    >
                      {yr.growth_rate_percent >= 0 ? "+" : ""}
                      {yr.growth_rate_percent}% YoY
                    </span>
                  )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
