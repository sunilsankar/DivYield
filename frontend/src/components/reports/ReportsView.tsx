import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  ResponsiveContainer,
  PieChart,
  Pie,
  Cell,
  Tooltip,
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Legend,
} from "recharts";
import { FileText, Download, Loader2, AlertTriangle, ChevronDown } from "lucide-react";
import { fetchReport, fetchReportPeriods } from "@/lib/api";
import { ReportData, ReportPeriodsResponse, ReportGroupBreakdown } from "@/types";
import { formatCurrency, formatPercent } from "@/lib/utils";
import { buildReportCsv, reportCsvFilename } from "@/lib/reportCsv";
import { buildReportPdf, reportPdfFilename, svgToPngDataUrl, ChartPng } from "@/lib/reportPdf";

const CHART_COLORS = [
  "#6366f1",
  "#8b5cf6",
  "#ec4899",
  "#f59e0b",
  "#10b981",
  "#3b82f6",
  "#ef4444",
  "#14b8a6",
  "#f97316",
  "#a855f7",
];

const COVERAGE_NOTES: Record<string, string> = {
  exact: "Exact valuations, captured from a daily portfolio snapshot.",
  approximate: "Approximate valuations, replayed from transactions using latest prices.",
  partial: "Partial coverage: some holdings have no transaction history and are excluded.",
};

function groupColor(index: number): string {
  return CHART_COLORS[index % CHART_COLORS.length];
}

function monthLabel(ym: string): string {
  const [year, month] = ym.split("-").map(Number);
  return new Date(year, month - 1, 1).toLocaleString(undefined, { month: "short" });
}

const TICK_STYLE = { fill: "#64748b", fontSize: 12 };

function Donut({ data }: { data: ReportGroupBreakdown[] }) {
  return (
    <ResponsiveContainer width="100%" height="100%">
      <PieChart>
        <Tooltip
          content={({ active, payload }) => {
            if (active && payload && payload.length) {
              const item = payload[0].payload as ReportGroupBreakdown;
              return (
                <div className="bg-slate-900 text-white rounded-xl px-3 py-2 shadow-lg text-xs">
                  <p className="font-semibold text-white">{item.name}</p>
                  <p className="text-emerald-400 font-bold mt-0.5">{formatCurrency(item.value)}</p>
                  <p className="text-slate-400 text-[11px]">{item.weight.toFixed(1)}% of portfolio</p>
                </div>
              );
            }
            return null;
          }}
        />
        <Pie
          data={data}
          dataKey="value"
          nameKey="name"
          innerRadius={58}
          outerRadius={86}
          paddingAngle={2}
          stroke="#ffffff"
          strokeWidth={2}
          isAnimationActive={false}
        >
          {data.map((entry, index) => (
            <Cell key={entry.name} fill={groupColor(index)} />
          ))}
        </Pie>
      </PieChart>
    </ResponsiveContainer>
  );
}

function GroupTable({ title, groups }: { title: string; groups: ReportGroupBreakdown[] }) {
  return (
    <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
      <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">{title}</h3>
      {groups.length === 0 ? (
        <p className="text-xs text-slate-500">No data for this period.</p>
      ) : (
        <table className="w-full text-xs">
          <thead>
            <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
              <th className="pb-2 pr-2 font-semibold">Group</th>
              <th className="pb-2 pr-2 font-semibold text-right">Value</th>
              <th className="pb-2 pr-2 font-semibold text-right">Weight</th>
              <th className="pb-2 font-semibold">Holdings</th>
            </tr>
          </thead>
          <tbody>
            {groups.map((group, index) => (
              <tr key={group.name} className="border-b border-slate-50 hover:bg-slate-50/70 transition-colors align-top">
                <td className="py-2 pr-2">
                  <span className="flex items-center gap-1.5 font-medium text-slate-800">
                    <span
                      className="w-2.5 h-2.5 rounded-full flex-shrink-0"
                      style={{ backgroundColor: groupColor(index) }}
                    />
                    {group.name}
                  </span>
                </td>
                <td className="py-2 pr-2 text-right font-semibold text-slate-900">
                  {formatCurrency(group.value)}
                </td>
                <td className="py-2 pr-2 text-right text-slate-600">{group.weight.toFixed(1)}%</td>
                <td className="py-2">
                  <span className="flex flex-wrap gap-1">
                    {group.holdings.map((ticker) => (
                      <span
                        key={ticker}
                        className="px-1.5 py-0.5 bg-slate-100 text-slate-600 rounded-md text-[10px] font-medium"
                      >
                        {ticker}
                      </span>
                    ))}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

/**
 * Renders the three report charts off-screen in a fixed light scheme so they
 * can be serialized to PNG for the PDF regardless of the app theme.
 */
const ExportCharts = React.forwardRef<HTMLDivElement, { report: ReportData }>(
  ({ report }, ref) => {
    const sectorData = report.diversification.by_sector;
    const countryData = report.diversification.by_country;
    const monthlyData = report.monthly_dividends.map((m) => ({
      name: monthLabel(m.month),
      received: m.received,
    }));
    return (
      <div
        ref={ref}
        aria-hidden="true"
        className="fixed top-0 pointer-events-none"
        style={{ left: -10000, width: 1000 }}
      >
        <div style={{ width: 330, height: 250 }}>
          <ResponsiveContainer width="100%" height="100%">
            <PieChart>
              <Pie
                data={sectorData}
                dataKey="value"
                nameKey="name"
                innerRadius={55}
                outerRadius={90}
                paddingAngle={2}
                stroke="#ffffff"
                isAnimationActive={false}
              >
                {sectorData.map((entry, index) => (
                  <Cell key={entry.name} fill={groupColor(index)} />
                ))}
              </Pie>
              <Legend wrapperStyle={{ fontSize: 10 }} />
            </PieChart>
          </ResponsiveContainer>
        </div>
        <div style={{ width: 330, height: 250 }}>
          <ResponsiveContainer width="100%" height="100%">
            <PieChart>
              <Pie
                data={countryData}
                dataKey="value"
                nameKey="name"
                innerRadius={55}
                outerRadius={90}
                paddingAngle={2}
                stroke="#ffffff"
                isAnimationActive={false}
              >
                {countryData.map((entry, index) => (
                  <Cell key={entry.name} fill={groupColor(index)} />
                ))}
              </Pie>
              <Legend wrapperStyle={{ fontSize: 10 }} />
            </PieChart>
          </ResponsiveContainer>
        </div>
        <div style={{ width: 700, height: 280 }}>
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={monthlyData} margin={{ top: 10, right: 10, left: 10, bottom: 0 }}>
              <CartesianGrid strokeDasharray="3 3" stroke="#e2e8f0" />
              <XAxis dataKey="name" tick={TICK_STYLE} />
              <YAxis tick={TICK_STYLE} />
              <Tooltip />
              <Bar dataKey="received" fill="#6366f1" isAnimationActive={false} radius={[3, 3, 0, 0]} />
            </BarChart>
          </ResponsiveContainer>
        </div>
      </div>
    );
  }
);

export const ReportsView: React.FC = () => {
  const [periods, setPeriods] = useState<ReportPeriodsResponse | null>(null);
  const [mode, setMode] = useState<"monthly" | "yearly">("monthly");
  const [year, setYear] = useState<number | null>(null);
  const [month, setMonth] = useState<number | null>(null);
  const [detailed, setDetailed] = useState(false);
  const [report, setReport] = useState<ReportData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [exporting, setExporting] = useState<"csv" | "pdf" | null>(null);
  const exportChartsRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    fetchReportPeriods()
      .then((data) => {
        setPeriods(data);
        const years = [...data.years].sort().reverse();
        if (years.length > 0) {
          const latestYear = Number(years[0]);
          setYear(latestYear);
          const months = data.months
            .filter((m) => m.startsWith(`${latestYear}-`))
            .sort()
            .reverse();
          setMonth(months.length > 0 ? Number(months[0].slice(5)) : null);
        }
      })
      .catch((err: Error) => setError(err.message));
  }, []);

  useEffect(() => {
    if (year === null) return;
    setLoading(true);
    setError(null);
    fetchReport(year, mode === "monthly" ? (month ?? undefined) : undefined)
      .then(setReport)
      .catch((err: Error) => setError(err.message))
      .finally(() => setLoading(false));
  }, [year, month, mode]);

  const years = useMemo(
    () => (periods ? [...periods.years].sort().reverse() : []),
    [periods]
  );

  const monthsForYear = useMemo(() => {
    if (!periods || year === null) return [];
    return periods.months
      .filter((m) => m.startsWith(`${year}-`))
      .map((m) => Number(m.slice(5)))
      .sort((a, b) => b - a);
  }, [periods, year]);

  const downloadCsv = () => {
    if (!report) return;
    // BOM so Excel opens UTF-8 correctly.
    const blob = new Blob(["\ufeff" + buildReportCsv(report)], { type: "text/csv;charset=utf-8;" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = reportCsvFilename(report);
    anchor.click();
    URL.revokeObjectURL(url);
  };

  const downloadPdf = async () => {
    if (!report) return;
    setExporting("pdf");
    setError(null);
    try {
      const svgs = Array.from(
        exportChartsRef.current?.querySelectorAll("svg") ?? []
      );
      const [sectorSvg, countrySvg, monthlySvg] = svgs;
      const toPng = async (svg: SVGSVGElement): Promise<ChartPng> => ({
        dataUrl: await svgToPngDataUrl(svg),
        widthPx: svg.clientWidth || 330,
        heightPx: svg.clientHeight || 250,
      });
      const [sectorChart, countryChart, monthlyChart] = await Promise.all([
        sectorSvg ? toPng(sectorSvg) : undefined,
        countrySvg ? toPng(countrySvg) : undefined,
        monthlySvg ? toPng(monthlySvg) : undefined,
      ]);
      const doc = buildReportPdf(report, { detailed, sectorChart, countryChart, monthlyChart });
      doc.save(reportPdfFilename(report));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to build the PDF.");
    } finally {
      setExporting(null);
    }
  };

  const statCards: Array<{ label: string; value: number }> = report
    ? [
        { label: "Value at period end", value: report.summary.value_at_period_end },
        { label: "Dividends received", value: report.summary.dividends_received },
        { label: "Interest received", value: report.summary.interest_received },
        { label: "Deposits", value: report.summary.deposits },
        { label: "Withdrawals", value: report.summary.withdrawals },
        { label: "Buys", value: report.summary.buys },
        { label: "Sells", value: report.summary.sells },
        { label: "Fees", value: report.summary.fees },
      ]
    : [];

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-col md:flex-row md:items-center md:justify-between gap-4">
        <div>
          <div className="flex items-center gap-2 mb-1">
            <h1 className="text-2xl font-bold text-slate-900 tracking-tight">Reporting</h1>
            <FileText className="w-5 h-5 text-indigo-600" />
          </div>
          <p className="text-sm text-slate-500 font-normal">
            Monthly and yearly portfolio statements with diversification, exportable to PDF or CSV.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={downloadCsv}
            disabled={!report || exporting !== null}
            className="flex items-center gap-1.5 px-4 py-2 bg-white border border-slate-200/80 rounded-lg text-sm font-medium text-slate-700 hover:bg-slate-50 transition-colors shadow-sm disabled:opacity-50 disabled:cursor-not-allowed"
          >
            <Download className="w-4 h-4" />
            Export CSV
          </button>
          <button
            onClick={downloadPdf}
            disabled={!report || exporting !== null}
            className="flex items-center gap-1.5 px-4 py-2 bg-indigo-600 text-white rounded-lg text-sm font-medium hover:bg-indigo-700 transition-colors shadow-sm disabled:opacity-50 disabled:cursor-not-allowed"
          >
            {exporting === "pdf" ? <Loader2 className="w-4 h-4 animate-spin" /> : <Download className="w-4 h-4" />}
            Export PDF
          </button>
        </div>
      </div>

      {/* Period selector */}
      <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-4 flex flex-wrap items-center gap-3">
        <div className="flex rounded-lg border border-slate-200/80 overflow-hidden">
          <button
            onClick={() => setMode("monthly")}
            className={`px-3 py-1.5 text-xs font-medium transition-colors ${
              mode === "monthly" ? "bg-indigo-600 text-white" : "bg-white text-slate-600 hover:bg-slate-50"
            }`}
          >
            Monthly
          </button>
          <button
            onClick={() => setMode("yearly")}
            className={`px-3 py-1.5 text-xs font-medium transition-colors ${
              mode === "yearly" ? "bg-indigo-600 text-white" : "bg-white text-slate-600 hover:bg-slate-50"
            }`}
          >
            Yearly
          </button>
        </div>

        <div className="relative">
          <select
            value={year ?? ""}
            onChange={(e) => setYear(Number(e.target.value))}
            className="appearance-none pl-3 pr-8 py-1.5 bg-white border border-slate-200/80 rounded-lg text-sm text-slate-700 focus:outline-none focus:ring-2 focus:ring-indigo-500/40"
          >
            {years.map((y) => (
              <option key={y} value={y}>
                {y}
              </option>
            ))}
          </select>
          <ChevronDown className="w-4 h-4 text-slate-400 absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none" />
        </div>

        {mode === "monthly" && (
          <div className="relative">
            <select
              value={month ?? ""}
              onChange={(e) => setMonth(Number(e.target.value))}
              className="appearance-none pl-3 pr-8 py-1.5 bg-white border border-slate-200/80 rounded-lg text-sm text-slate-700 focus:outline-none focus:ring-2 focus:ring-indigo-500/40"
            >
              {monthsForYear.map((m) => (
                <option key={m} value={m}>
                  {new Date(year ?? 2025, m - 1, 1).toLocaleString(undefined, { month: "long" })}
                </option>
              ))}
            </select>
            <ChevronDown className="w-4 h-4 text-slate-400 absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none" />
          </div>
        )}

        <div className="flex rounded-lg border border-slate-200/80 overflow-hidden ml-auto">
          <button
            onClick={() => setDetailed(false)}
            className={`px-3 py-1.5 text-xs font-medium transition-colors ${
              !detailed ? "bg-slate-800 text-white" : "bg-white text-slate-600 hover:bg-slate-50"
            }`}
          >
            Summary
          </button>
          <button
            onClick={() => setDetailed(true)}
            className={`px-3 py-1.5 text-xs font-medium transition-colors ${
              detailed ? "bg-slate-800 text-white" : "bg-white text-slate-600 hover:bg-slate-50"
            }`}
          >
            Detailed
          </button>
        </div>
      </div>

      {error && (
        <div className="flex items-center gap-2 px-4 py-3 bg-rose-50 border border-rose-200 rounded-xl text-sm text-rose-700">
          <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          {error}
        </div>
      )}

      {loading && (
        <div className="flex items-center justify-center py-16 text-slate-500">
          <Loader2 className="w-5 h-5 animate-spin mr-2" />
          Building the statement…
        </div>
      )}

      {!loading && !error && report && (
        <>
          {/* Coverage notice */}
          <div className="flex items-start gap-2 px-4 py-3 bg-indigo-50/70 border border-indigo-100 rounded-xl text-xs text-slate-600">
            <span className="px-2 py-0.5 bg-indigo-600 text-white rounded-full text-[10px] font-bold uppercase tracking-wide mt-0.5">
              {report.coverage}
            </span>
            <span>{COVERAGE_NOTES[report.coverage] ?? "Period-end valuation."}</span>
          </div>

          {/* Summary cards */}
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
            {statCards.map((stat) => (
              <div
                key={stat.label}
                className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-4"
              >
                <p className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                  {stat.label}
                </p>
                <p className="text-xl font-bold text-slate-900 mt-1 tabular-nums">
                  {formatCurrency(stat.value)}
                </p>
              </div>
            ))}
          </div>

          {/* Diversification charts */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
              <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-2">Allocation by Sector</h3>
              <div className="h-64">
                <Donut data={report.diversification.by_sector} />
              </div>
            </div>
            <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
              <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-2">Allocation by Country</h3>
              <div className="h-64">
                <Donut data={report.diversification.by_country} />
              </div>
            </div>
          </div>

          {/* Diversification metrics */}
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            {[
              { label: "Holdings", value: String(report.diversification.holding_count) },
              { label: "Top-5 weight", value: formatPercent(report.diversification.top_5_weight) },
              { label: "HHI (lower = more diversified)", value: report.diversification.hhi.toFixed(0) },
            ].map((metric) => (
              <div
                key={metric.label}
                className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-4 flex items-baseline justify-between"
              >
                <span className="text-xs text-slate-500">{metric.label}</span>
                <span className="text-lg font-bold text-slate-900 tabular-nums">{metric.value}</span>
              </div>
            ))}
          </div>

          {/* Monthly dividends */}
          <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
            <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-2">
              Dividends Received by Month
            </h3>
            <div className="h-64">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  data={report.monthly_dividends.map((m) => ({
                    name: monthLabel(m.month),
                    received: m.received,
                  }))}
                  margin={{ top: 10, right: 10, left: 10, bottom: 0 }}
                >
                  <CartesianGrid strokeDasharray="3 3" stroke="#e2e8f0" />
                  <XAxis dataKey="name" tick={TICK_STYLE} />
                  <YAxis tick={TICK_STYLE} />
                  <Tooltip
                    content={({ active, payload }) => {
                      if (active && payload && payload.length) {
                        return (
                          <div className="bg-slate-900 text-white rounded-xl px-3 py-2 shadow-lg text-xs">
                            <p className="font-semibold text-white">{payload[0].payload.name}</p>
                            <p className="text-emerald-400 font-bold mt-0.5">
                              {formatCurrency(Number(payload[0].value))}
                            </p>
                          </div>
                        );
                      }
                      return null;
                    }}
                  />
                  <Bar dataKey="received" fill="#6366f1" isAnimationActive={false} radius={[3, 3, 0, 0]} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          </div>

          {/* Group tables */}
          <GroupTable title="Holdings by Sector" groups={report.diversification.by_sector} />
          <GroupTable title="Holdings by Country / Region" groups={report.diversification.by_country} />

          {/* Detailed tables */}
          {detailed && (
            <>
              <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
                <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">Transactions</h3>
                {report.transactions.length === 0 ? (
                  <p className="text-xs text-slate-500">No transactions in this period.</p>
                ) : (
                  <div className="overflow-x-auto">
                    <table className="w-full text-xs min-w-[560px]">
                      <thead>
                        <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                          <th className="pb-2 pr-2 font-semibold">Date</th>
                          <th className="pb-2 pr-2 font-semibold">Type</th>
                          <th className="pb-2 pr-2 font-semibold">Ticker</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Qty</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Price</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Amount</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Fees</th>
                          <th className="pb-2 font-semibold">Currency</th>
                        </tr>
                      </thead>
                      <tbody>
                        {report.transactions.map((txn, index) => (
                          <tr key={index} className="border-b border-slate-50 hover:bg-slate-50/70 transition-colors">
                            <td className="py-2 pr-2 text-slate-600">{txn.date}</td>
                            <td className="py-2 pr-2">
                              <span className="px-1.5 py-0.5 bg-slate-100 text-slate-700 rounded-md text-[10px] font-semibold">
                                {txn.type}
                              </span>
                            </td>
                            <td className="py-2 pr-2 font-medium text-slate-800">{txn.ticker ?? "—"}</td>
                            <td className="py-2 pr-2 text-right text-slate-600 tabular-nums">
                              {txn.quantity === 0 ? "—" : txn.quantity}
                            </td>
                            <td className="py-2 pr-2 text-right text-slate-600 tabular-nums">
                              {txn.price === 0 ? "—" : formatCurrency(txn.price, txn.currency)}
                            </td>
                            <td className="py-2 pr-2 text-right font-semibold text-slate-900 tabular-nums">
                              {formatCurrency(txn.amount, txn.currency)}
                            </td>
                            <td className="py-2 pr-2 text-right text-slate-600 tabular-nums">
                              {txn.fees === 0 ? "—" : formatCurrency(txn.fees, txn.currency)}
                            </td>
                            <td className="py-2 text-slate-600">{txn.currency}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>

              <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
                <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">Dividends Received</h3>
                {report.dividends.length === 0 ? (
                  <p className="text-xs text-slate-500">No dividends received in this period.</p>
                ) : (
                  <div className="overflow-x-auto">
                    <table className="w-full text-xs min-w-[420px]">
                      <thead>
                        <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                          <th className="pb-2 pr-2 font-semibold">Payment date</th>
                          <th className="pb-2 pr-2 font-semibold">Ticker</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Amount</th>
                          <th className="pb-2 font-semibold">Currency</th>
                        </tr>
                      </thead>
                      <tbody>
                        {report.dividends.map((dividend, index) => (
                          <tr key={index} className="border-b border-slate-50 hover:bg-slate-50/70 transition-colors">
                            <td className="py-2 pr-2 text-slate-600">{dividend.payment_date}</td>
                            <td className="py-2 pr-2 font-medium text-slate-800">{dividend.ticker}</td>
                            <td className="py-2 pr-2 text-right font-semibold text-emerald-600 tabular-nums">
                              {formatCurrency(dividend.amount, dividend.currency)}
                            </td>
                            <td className="py-2 text-slate-600">{dividend.currency}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </>
          )}
        </>
      )}

      {!loading && !error && !report && periods && (
        <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-10 text-center">
          <p className="font-semibold text-slate-800 text-sm">No completed periods yet</p>
          <p className="text-xs text-slate-500 mt-1">
            Run a sync and check back once a full calendar month has passed.
          </p>
        </div>
      )}

      {/* Off-screen light-scheme charts used for PDF export */}
      {report && <ExportCharts ref={exportChartsRef} report={report} />}
    </div>
  );
};
