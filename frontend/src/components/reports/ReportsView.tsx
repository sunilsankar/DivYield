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
import { fetchDividends, fetchExpectedDividends, fetchReport, fetchReportPeriods } from "@/lib/api";
import { ApiDividendItem, ReportData, ReportPeriodsResponse, ReportGroupBreakdown } from "@/types";
import { formatCurrency, formatPercent } from "@/lib/utils";
import { buildReportCsv, reportCsvFilename } from "@/lib/reportCsv";
import {
  buildDividendHistoryMatrix,
  buildHoldingsAllocation,
  buildMonthOnMonthRows,
  buildPreviousYearPayouts,
  buildReportPdf,
  dividendDateString,
  imageUrlToPngDataUrl,
  reportPdfFilename,
  resolveMonthlyStreamData,
  SHORT_MONTHS,
  svgToPngDataUrl,
  ChartPng,
} from "@/lib/reportPdf";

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
const ExportCharts = React.forwardRef<
  HTMLDivElement,
  {
    report: ReportData;
    reportYear: number;
    reportMonth?: number;
    receivedDividends: ApiDividendItem[];
    expectedDividends: ApiDividendItem[];
  }
>(({ report, reportYear, reportMonth, receivedDividends, expectedDividends }, ref) => {
  const sectorData = report.diversification.by_sector;
  const countryData = report.diversification.by_country;
  const fullStream = resolveMonthlyStreamData(
    reportYear,
    receivedDividends,
    expectedDividends,
    report.monthly_dividends
  );
  const scopedPoints =
    reportMonth !== undefined && reportMonth >= 1 && reportMonth <= 12
      ? [fullStream[reportMonth - 1]].filter(Boolean)
      : fullStream;
  const monthlyData = scopedPoints.map((point) => ({
    name: reportMonth ? `${point.month} ${reportYear}` : point.month,
    received: point.received,
    expected: point.expected,
  }));
  const hasExpected = monthlyData.some((item) => item.expected > 0);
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
            <Legend wrapperStyle={{ fontSize: 10 }} />
            <Bar
              dataKey="received"
              name="Received"
              fill="#10b981"
              isAnimationActive={false}
              radius={[3, 3, 0, 0]}
            />
            {hasExpected && (
              <Bar
                dataKey="expected"
                name="Forecast"
                fill="#6366f1"
                isAnimationActive={false}
                radius={[3, 3, 0, 0]}
              />
            )}
          </BarChart>
        </ResponsiveContainer>
      </div>
    </div>
  );
});

export const ReportsView: React.FC<{ appVersion?: string }> = ({ appVersion }) => {
  const [periods, setPeriods] = useState<ReportPeriodsResponse | null>(null);
  const [mode, setMode] = useState<"monthly" | "yearly">("monthly");
  const [year, setYear] = useState<number | null>(null);
  const [month, setMonth] = useState<number | null>(null);
  const [detailed, setDetailed] = useState(false);
  const [report, setReport] = useState<ReportData | null>(null);
  const [receivedDividends, setReceivedDividends] = useState<ApiDividendItem[]>([]);
  const [expectedDividends, setExpectedDividends] = useState<ApiDividendItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [exporting, setExporting] = useState<"csv" | "pdf" | null>(null);
  const [showAllPriorPayouts, setShowAllPriorPayouts] = useState(false);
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

    Promise.allSettled([fetchDividends(), fetchExpectedDividends()]).then(([recRes, expRes]) => {
      if (recRes.status === "fulfilled") setReceivedDividends(recRes.value.dividends);
      if (expRes.status === "fulfilled") setExpectedDividends(expRes.value.dividends);
    });
  }, []);

  const monthsForYear = useMemo(() => {
    if (!periods || year === null) return [];
    return periods.months
      .filter((m) => m.startsWith(`${year}-`))
      .map((m) => Number(m.slice(5)))
      .sort((a, b) => b - a);
  }, [periods, year]);

  useEffect(() => {
    if (year === null) return;
    if (mode === "monthly" && monthsForYear.length > 0 && (month === null || !monthsForYear.includes(month))) {
      setMonth(monthsForYear[0]);
      return;
    }
    setLoading(true);
    setError(null);
    fetchReport(year, mode === "monthly" ? (month ?? undefined) : undefined)
      .then(setReport)
      .catch((err: Error) => setError(err.message))
      .finally(() => setLoading(false));
  }, [year, month, mode, monthsForYear]);

  const years = useMemo(
    () => (periods ? [...periods.years].sort().reverse() : []),
    [periods]
  );

  const saveReportFile = async (filename: string, contentType: string, data: BlobPart) => {
    const triggerAnchor = (href: string) => {
      const anchor = document.createElement("a");
      anchor.href = href;
      anchor.download = filename;
      anchor.style.display = "none";
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();
    };

    if ("__TAURI_INTERNALS__" in window) {
      const res = await fetch(`/api/v1/export/stage?filename=${encodeURIComponent(filename)}`, {
        method: "POST",
        headers: { "Content-Type": contentType },
        body: data,
      });
      if (!res.ok) {
        throw new Error(`Failed to stage export (${res.status})`);
      }
      const { url } = (await res.json()) as { url: string };
      triggerAnchor(url);
      return;
    }

    const blob = new Blob([data], { type: `${contentType};charset=utf-8;` });
    const url = URL.createObjectURL(blob);
    triggerAnchor(url);
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  const downloadCsv = async () => {
    if (!report) return;
    setExporting("csv");
    setError(null);
    try {
      // BOM so Excel opens UTF-8 correctly.
      await saveReportFile(reportCsvFilename(report), "text/csv", "\ufeff" + buildReportCsv(report));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to build the CSV.");
    } finally {
      setExporting(null);
    }
  };

  const downloadPdf = async () => {
    if (!report) return;
    setExporting("pdf");
    setError(null);
    try {
      const svgs = Array.from(
        exportChartsRef.current?.querySelectorAll<SVGSVGElement>(".recharts-wrapper > svg") ?? []
      );
      const [sectorSvg, countrySvg, monthlySvg] = svgs;
      const toPng = async (svg: SVGSVGElement): Promise<ChartPng | undefined> => {
        try {
          return {
            dataUrl: await svgToPngDataUrl(svg),
            widthPx: svg.clientWidth || 330,
            heightPx: svg.clientHeight || 250,
          };
        } catch {
          return undefined;
        }
      };
      const [logoDataUrl, sectorChart, countryChart, monthlyChart] = await Promise.all([
        imageUrlToPngDataUrl("/favicon.svg").catch(() => undefined),
        sectorSvg ? toPng(sectorSvg) : undefined,
        countrySvg ? toPng(countrySvg) : undefined,
        monthlySvg ? toPng(monthlySvg) : undefined,
      ]);
      const reportYear = year ?? (Number(report.period.slice(0, 4)) || new Date().getFullYear());
      const doc = buildReportPdf(report, {
        detailed,
        appVersion,
        logoDataUrl,
        reportYear,
        reportMonth: activeReportMonth,
        receivedDividends,
        expectedDividends,
        sectorChart,
        countryChart,
        monthlyChart,
      });
      await saveReportFile(reportPdfFilename(report), "application/pdf", doc.output("arraybuffer"));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to build the PDF.");
    } finally {
      setExporting(null);
    }
  };

  const reportYear = useMemo(
    () => year ?? (Number(report?.period.slice(0, 4)) || new Date().getFullYear()),
    [year, report]
  );

  const activeReportMonth = mode === "monthly" ? (month ?? undefined) : undefined;

  const streamPoints = useMemo(
    () =>
      resolveMonthlyStreamData(
        reportYear,
        receivedDividends,
        expectedDividends,
        report?.monthly_dividends ?? []
      ),
    [reportYear, receivedDividends, expectedDividends, report]
  );

  const scopedStreamPoints = useMemo(() => {
    if (activeReportMonth && activeReportMonth >= 1 && activeReportMonth <= 12) {
      return [streamPoints[activeReportMonth - 1]].filter(Boolean);
    }
    return streamPoints;
  }, [streamPoints, activeReportMonth]);

  const historyMatrix = useMemo(
    () => buildDividendHistoryMatrix(receivedDividends, expectedDividends),
    [receivedDividends, expectedDividends]
  );

  const momReport = useMemo(
    () => buildMonthOnMonthRows(reportYear, streamPoints, historyMatrix, activeReportMonth),
    [reportYear, streamPoints, historyMatrix, activeReportMonth]
  );

  const scopeLabel = activeReportMonth ? (report?.period_label ?? String(reportYear)) : String(reportYear);

  const holdingsAlloc = useMemo(
    () =>
      report
        ? buildHoldingsAllocation(report.holdings_at_end, report.summary.value_at_period_end)
        : [],
    [report]
  );

  const previousYears = useMemo(
    () => historyMatrix.filter((row) => row.year < reportYear),
    [historyMatrix, reportYear]
  );

  const priorPayouts = useMemo(
    () => buildPreviousYearPayouts(reportYear, receivedDividends),
    [reportYear, receivedDividends]
  );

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
          {/* Coverage & statement mode notice */}
          <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 bg-indigo-50/70 border border-indigo-100 rounded-xl text-xs text-slate-600">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="px-2 py-0.5 bg-indigo-600 text-white rounded-full text-[10px] font-bold uppercase tracking-wide">
                {report.period_label}
              </span>
              <span className="px-2 py-0.5 bg-indigo-100 text-indigo-800 rounded-full text-[10px] font-bold uppercase tracking-wide">
                {report.coverage}
              </span>
              <span>{COVERAGE_NOTES[report.coverage] ?? "Period-end valuation."}</span>
            </div>
            <div className="flex items-center gap-2">
              <span
                className={`px-2 py-0.5 rounded-full text-[10px] font-bold uppercase tracking-wide ${
                  detailed ? "bg-slate-800 text-white" : "bg-white text-slate-700 border border-slate-200"
                }`}
              >
                {detailed ? "Detailed" : "Summary"}
              </span>
              <span className="text-[11px] text-slate-500">
                {detailed
                  ? `${holdingsAlloc.length} holdings · ${report.transactions.length} transactions · ${report.dividends.length} period divs · ${priorPayouts.length} prior payouts`
                  : "Executive overview — switch to Detailed for holdings, transactions & payout rows"}
              </span>
            </div>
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
              <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-2">
                Portfolio Allocation by Sector
              </h3>
              <div className="h-64">
                <Donut data={report.diversification.by_sector} />
              </div>
            </div>
            <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
              <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-2">
                Portfolio Allocation by Country
              </h3>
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

          {/* Monthly Dividend Stream */}
          <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
            <div className="flex flex-wrap items-center justify-between gap-2 mb-2">
              <h3 className="text-sm font-bold text-slate-900 tracking-tight">
                Monthly Dividend Stream ({scopeLabel})
              </h3>
              <div className="flex items-center gap-3 text-xs text-slate-600">
                <span>
                  Received: <strong className="text-emerald-600">{formatCurrency(momReport.totalReceived)}</strong>
                </span>
                {momReport.totalExpected > 0 && (
                  <span>
                    Forecast: <strong className="text-indigo-600">{formatCurrency(momReport.totalExpected)}</strong>
                  </span>
                )}
              </div>
            </div>
            <div className="h-64">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  data={scopedStreamPoints.map((p) => ({
                    name: activeReportMonth ? `${p.month} ${reportYear}` : p.month,
                    received: p.received,
                    expected: p.expected,
                  }))}
                  margin={{ top: 10, right: 10, left: 10, bottom: 0 }}
                >
                  <CartesianGrid strokeDasharray="3 3" stroke="#e2e8f0" />
                  <XAxis dataKey="name" tick={TICK_STYLE} />
                  <YAxis tick={TICK_STYLE} />
                  <Tooltip
                    content={({ active, payload }) => {
                      if (active && payload && payload.length) {
                        const row = payload[0].payload as {
                          name: string;
                          received: number;
                          expected: number;
                        };
                        return (
                          <div className="bg-slate-900 text-white rounded-xl px-3 py-2 shadow-lg text-xs space-y-0.5">
                            <p className="font-semibold text-white">
                              {activeReportMonth ? row.name : `${row.name} ${reportYear}`}
                            </p>
                            <p className="text-emerald-400 font-bold">
                              Received: {formatCurrency(row.received)}
                            </p>
                            {row.expected > 0 && (
                              <p className="text-indigo-300 font-bold">
                                Forecast: {formatCurrency(row.expected)}
                              </p>
                            )}
                          </div>
                        );
                      }
                      return null;
                    }}
                  />
                  <Legend wrapperStyle={{ fontSize: 11 }} />
                  <Bar
                    dataKey="received"
                    name="Received"
                    fill="#10b981"
                    isAnimationActive={false}
                    radius={[3, 3, 0, 0]}
                  />
                  {momReport.totalExpected > 0 && (
                    <Bar
                      dataKey="expected"
                      name="Forecast"
                      fill="#6366f1"
                      isAnimationActive={false}
                      radius={[3, 3, 0, 0]}
                    />
                  )}
                </BarChart>
              </ResponsiveContainer>
            </div>
          </div>

          {/* Month-on-Month Dividend Report */}
          <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
            <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">
              Month-on-Month Dividend Report ({scopeLabel})
            </h3>
            <div className="overflow-x-auto">
              <table className="w-full text-xs min-w-[560px]">
                <thead>
                  <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                    <th className="pb-2 pr-2 font-semibold">Month</th>
                    <th className="pb-2 pr-2 font-semibold text-right">Received</th>
                    <th className="pb-2 pr-2 font-semibold text-right">Forecast</th>
                    <th className="pb-2 pr-2 font-semibold text-right">Total</th>
                    <th className="pb-2 pr-2 font-semibold text-right">MoM Change</th>
                    <th className="pb-2 pr-2 font-semibold text-right">MoM %</th>
                    <th className="pb-2 font-semibold text-right">YoY vs {reportYear - 1}</th>
                  </tr>
                </thead>
                <tbody>
                  {momReport.rows.map((row) => (
                    <tr key={row.monthIndex} className="border-b border-slate-50 hover:bg-slate-50/70">
                      <td className="py-1.5 pr-2 font-medium text-slate-800">{row.label}</td>
                      <td className="py-1.5 pr-2 text-right text-emerald-700 tabular-nums">
                        {formatCurrency(row.received)}
                      </td>
                      <td className="py-1.5 pr-2 text-right text-indigo-600 tabular-nums">
                        {formatCurrency(row.expected)}
                      </td>
                      <td className="py-1.5 pr-2 text-right font-semibold text-slate-900 tabular-nums">
                        {formatCurrency(row.total)}
                      </td>
                      <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">
                        {row.delta === null
                          ? "—"
                          : `${row.delta > 0 ? "+" : row.delta < 0 ? "-" : ""}${formatCurrency(Math.abs(row.delta))}`}
                      </td>
                      <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">{row.momPct}</td>
                      <td className="py-1.5 text-right text-slate-600 tabular-nums">{row.yoyPct}</td>
                    </tr>
                  ))}
                  {!activeReportMonth && (
                    <tr className="border-t border-slate-200 font-bold text-slate-900">
                      <td className="pt-2 pr-2">Total</td>
                      <td className="pt-2 pr-2 text-right text-emerald-700 tabular-nums">
                        {formatCurrency(momReport.totalReceived)}
                      </td>
                      <td className="pt-2 pr-2 text-right text-indigo-600 tabular-nums">
                        {formatCurrency(momReport.totalExpected)}
                      </td>
                      <td className="pt-2 pr-2 text-right tabular-nums">
                        {formatCurrency(momReport.grandTotal)}
                      </td>
                      <td className="pt-2 pr-2 text-right">—</td>
                      <td className="pt-2 pr-2 text-right">—</td>
                      <td className="pt-2 text-right tabular-nums">{momReport.totalYoyPct}</td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>

          {/* Dividend Calendar Matrix (All Years) */}
          {historyMatrix.length > 0 && (
            <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
              <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">
                Dividend Calendar Matrix (All Years)
              </h3>
              <div className="overflow-x-auto">
                <table className="w-full text-xs min-w-[680px]">
                  <thead>
                    <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                      <th className="pb-2 pr-2 font-semibold">Year</th>
                      {SHORT_MONTHS.map((m) => (
                        <th key={m} className="pb-2 px-1 font-semibold text-right">
                          {m}
                        </th>
                      ))}
                      <th className="pb-2 pl-2 font-semibold text-right">Total</th>
                    </tr>
                  </thead>
                  <tbody>
                    {historyMatrix.map((row) => (
                      <tr key={row.year} className="border-b border-slate-50 hover:bg-slate-50/70">
                        <td className="py-1.5 pr-2 font-bold text-slate-900">{row.year}</td>
                        {row.months.map((m, idx) => (
                          <td key={idx} className="py-1.5 px-1 text-right text-slate-600 tabular-nums">
                            {m.total > 0 ? m.total.toFixed(0) : "—"}
                          </td>
                        ))}
                        <td className="py-1.5 pl-2 text-right font-bold text-slate-900 tabular-nums">
                          {formatCurrency(row.annualTotal)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* Detailed tables */}
          {detailed && (
            <>
              <GroupTable title="Holdings by Sector" groups={report.diversification.by_sector} />
              <GroupTable title="Holdings by Country / Region" groups={report.diversification.by_country} />

              {holdingsAlloc.length > 0 && (
                <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
                  <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">
                    Portfolio Allocation by Holding
                  </h3>
                  <div className="overflow-x-auto">
                    <table className="w-full text-xs min-w-[560px]">
                      <thead>
                        <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                          <th className="pb-2 pr-2 font-semibold">Ticker</th>
                          <th className="pb-2 pr-2 font-semibold">Company</th>
                          <th className="pb-2 pr-2 font-semibold">Sector</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Qty</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Price</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Value</th>
                          <th className="pb-2 font-semibold text-right">Weight</th>
                        </tr>
                      </thead>
                      <tbody>
                        {holdingsAlloc.map((h) => (
                          <tr key={h.ticker} className="border-b border-slate-50 hover:bg-slate-50/70">
                            <td className="py-1.5 pr-2 font-semibold text-slate-900">{h.ticker}</td>
                            <td className="py-1.5 pr-2 text-slate-700">{h.name}</td>
                            <td className="py-1.5 pr-2 text-slate-500">{h.sector}</td>
                            <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">
                              {h.quantity.toFixed(2)}
                            </td>
                            <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">
                              {formatCurrency(h.price, h.currency)}
                            </td>
                            <td className="py-1.5 pr-2 text-right font-semibold text-slate-900 tabular-nums">
                              {formatCurrency(h.marketValue, h.currency)}
                            </td>
                            <td className="py-1.5 text-right text-slate-600 tabular-nums">
                              {formatPercent(h.weightPct)}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}

              {previousYears.length > 0 && (
                <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
                  <h3 className="text-sm font-bold text-slate-900 tracking-tight mb-3">
                    Previous Years Dividend Calendar Summary
                  </h3>
                  <div className="overflow-x-auto">
                    <table className="w-full text-xs min-w-[520px]">
                      <thead>
                        <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                          <th className="pb-2 pr-2 font-semibold">Year</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Payouts</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Active Months</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Total Received</th>
                          <th className="pb-2 font-semibold">Top Dividend Payers</th>
                        </tr>
                      </thead>
                      <tbody>
                        {previousYears.map((row) => (
                          <tr key={row.year} className="border-b border-slate-50 hover:bg-slate-50/70">
                            <td className="py-1.5 pr-2 font-bold text-slate-900">{row.year}</td>
                            <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">
                              {row.payoutCount}
                            </td>
                            <td className="py-1.5 pr-2 text-right text-slate-600 tabular-nums">
                              {row.activeMonths} / 12
                            </td>
                            <td className="py-1.5 pr-2 text-right font-semibold text-emerald-700 tabular-nums">
                              {formatCurrency(row.annualReceived)}
                            </td>
                            <td className="py-1.5 text-slate-600">{row.topPayers.join(", ")}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}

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

              {priorPayouts.length > 0 && (
                <div className="theme-card bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6">
                  <div className="flex items-center justify-between gap-2 mb-3">
                    <h3 className="text-sm font-bold text-slate-900 tracking-tight">
                      Previous Years Dividend Calendar Payouts (&lt; {reportYear})
                    </h3>
                    {priorPayouts.length > 50 && (
                      <button
                        type="button"
                        onClick={() => setShowAllPriorPayouts((prev) => !prev)}
                        className="text-xs font-medium text-indigo-600 hover:underline"
                      >
                        {showAllPriorPayouts
                          ? "Show latest 50"
                          : `Show all ${priorPayouts.length}`}
                      </button>
                    )}
                  </div>
                  <div className="overflow-x-auto">
                    <table className="w-full text-xs min-w-[460px]">
                      <thead>
                        <tr className="text-left text-[11px] uppercase tracking-wider text-slate-400 border-b border-slate-100">
                          <th className="pb-2 pr-2 font-semibold">Payment date</th>
                          <th className="pb-2 pr-2 font-semibold">Ticker</th>
                          <th className="pb-2 pr-2 font-semibold">Company</th>
                          <th className="pb-2 pr-2 font-semibold text-right">Amount</th>
                          <th className="pb-2 font-semibold">Currency</th>
                        </tr>
                      </thead>
                      <tbody>
                        {(showAllPriorPayouts ? priorPayouts : priorPayouts.slice(0, 50)).map(
                          (dividend, index) => (
                            <tr
                              key={dividend.id ?? index}
                              className="border-b border-slate-50 hover:bg-slate-50/70 transition-colors"
                            >
                              <td className="py-1.5 pr-2 text-slate-600">
                                {dividendDateString(dividend).slice(0, 10)}
                              </td>
                              <td className="py-1.5 pr-2 font-medium text-slate-800">{dividend.ticker}</td>
                              <td className="py-1.5 pr-2 text-slate-600">
                                {dividend.company_name ?? dividend.ticker}
                              </td>
                              <td className="py-1.5 pr-2 text-right font-semibold text-emerald-600 tabular-nums">
                                {formatCurrency(dividend.amount, dividend.currency)}
                              </td>
                              <td className="py-1.5 text-slate-600">{dividend.currency}</td>
                            </tr>
                          )
                        )}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}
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
      {report && (
        <ExportCharts
          ref={exportChartsRef}
          report={report}
          reportYear={reportYear}
          reportMonth={activeReportMonth}
          receivedDividends={receivedDividends}
          expectedDividends={expectedDividends}
        />
      )}
    </div>
  );
};
