// Client-side PDF report via jsPDF + jspdf-autotable.
// Charts are Recharts SVGs rasterized to PNG by the view and passed in.
// Canvas rendering is unavailable in jsdom, so this module is verified manually.

import { jsPDF } from "jspdf";
import autoTable from "jspdf-autotable";
import { ApiDividendItem, ReportData } from "../types";

export const SHORT_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;

export interface MonthlyStreamPoint {
  month: string;
  monthIndex: number;
  received: number;
  expected: number;
  total: number;
}

export interface MonthOnMonthRow {
  label: string;
  monthIndex: number;
  received: number;
  expected: number;
  total: number;
  delta: number | null;
  momPct: string;
  yoyPct: string;
}

export interface HoldingAllocationRow {
  ticker: string;
  name: string;
  sector: string;
  quantity: number;
  price: number;
  marketValue: number;
  weightPct: number;
  currency: string;
}

export interface YearCalendarSummary {
  year: number;
  months: { received: number; expected: number; total: number }[];
  annualReceived: number;
  annualExpected: number;
  annualTotal: number;
  payoutCount: number;
  activeMonths: number;
  topPayers: string[];
}

export interface ChartPng {
  dataUrl: string;
  /** CSS pixel size of the source chart; used to keep aspect ratio. */
  widthPx: number;
  heightPx: number;
}

function money(value: number): string {
  return value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

export const REPORT_GITHUB_URL = "https://github.com/sunilsankar/DivYield";

async function rasterizeImageToPng(
  src: string,
  fallbackWidth: number,
  fallbackHeight: number,
  scale: number,
  background?: string
): Promise<string> {
  const image = new Image();
  image.src = src;
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("Failed to render image for export"));
  });

  const width = Math.max(1, image.width || fallbackWidth) * scale;
  const height = Math.max(1, image.height || fallbackHeight) * scale;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");
  if (background) {
    ctx.fillStyle = background;
    ctx.fillRect(0, 0, width, height);
  }
  ctx.drawImage(image, 0, 0, width, height);
  return canvas.toDataURL("image/png");
}

/** Serialize an SVG element's markup and rasterize it on a canvas. */
export async function svgToPngDataUrl(svg: SVGSVGElement, scale = 2): Promise<string> {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const rect = svg.getBoundingClientRect();
  const cssWidth = Math.max(
    1,
    Math.round(rect.width || svg.clientWidth || Number(svg.getAttribute("width")) || 330)
  );
  const cssHeight = Math.max(
    1,
    Math.round(rect.height || svg.clientHeight || Number(svg.getAttribute("height")) || 250)
  );
  if (!clone.getAttribute("width")) clone.setAttribute("width", String(cssWidth));
  if (!clone.getAttribute("height")) clone.setAttribute("height", String(cssHeight));
  const markup = new XMLSerializer().serializeToString(clone);
  const encoded = btoa(unescape(encodeURIComponent(markup)));
  return rasterizeImageToPng(
    `data:image/svg+xml;base64,${encoded}`,
    cssWidth,
    cssHeight,
    scale,
    "#ffffff"
  );
}

/** Rasterize a same-origin icon or SVG asset to a transparent PNG data URL. */
export async function imageUrlToPngDataUrl(url: string, sizePx = 128): Promise<string> {
  return rasterizeImageToPng(url, sizePx, sizePx, 1);
}

const MARGIN = 14;
const PAGE_WIDTH = 210;
const CONTENT_WIDTH = PAGE_WIDTH - MARGIN * 2;
const SAFE_BOTTOM_Y = 276;

function round2(value: number): number {
  return Math.round(value * 100) / 100;
}

function signedMoney(value: number): string {
  const abs = money(Math.abs(value));
  return value > 0 ? `+${abs}` : value < 0 ? `-${abs}` : abs;
}

function formatPctDelta(current: number, previous: number): string {
  if (previous <= 0) return "-";
  const pct = ((current - previous) / previous) * 100;
  const sign = pct > 0 ? "+" : "";
  return `${sign}${pct.toFixed(1)}%`;
}

export function dividendDateString(item: ApiDividendItem): string {
  return item.payment_date || item.ex_dividend_date || item.record_date || "";
}

function parseYearMonth(dateStr: string): { year: number; monthIndex: number } | null {
  const match = /^(\d{4})-(\d{2})/.exec(dateStr);
  if (!match) return null;
  const year = Number(match[1]);
  const monthIndex = Number(match[2]) - 1;
  if (monthIndex < 0 || monthIndex > 11 || Number.isNaN(year)) return null;
  return { year, monthIndex };
}

/** Build a 12-month Jan-Dec dividend stream (received + forecast) for a given year. */
export function buildMonthlyDividendStreamData(
  year: number,
  received: ApiDividendItem[] = [],
  expected: ApiDividendItem[] = []
): MonthlyStreamPoint[] {
  const points: MonthlyStreamPoint[] = SHORT_MONTHS.map((month, monthIndex) => ({
    month,
    monthIndex,
    received: 0,
    expected: 0,
    total: 0,
  }));

  for (const item of received) {
    const ym = parseYearMonth(dividendDateString(item));
    if (ym && ym.year === year) {
      points[ym.monthIndex].received += item.amount || 0;
    }
  }
  for (const item of expected) {
    const ym = parseYearMonth(dividendDateString(item));
    if (ym && ym.year === year) {
      points[ym.monthIndex].expected += item.amount || 0;
    }
  }

  for (const point of points) {
    point.received = round2(point.received);
    point.expected = round2(point.expected);
    point.total = round2(point.received + point.expected);
  }
  return points;
}

/** Resolve the 12-month dividend stream from live feeds or fall back to report monthly data. */
export function resolveMonthlyStreamData(
  year: number,
  received: ApiDividendItem[] = [],
  expected: ApiDividendItem[] = [],
  fallbackMonthly: ReportData["monthly_dividends"] = []
): MonthlyStreamPoint[] {
  if (received.length > 0 || expected.length > 0) {
    return buildMonthlyDividendStreamData(year, received, expected);
  }
  return SHORT_MONTHS.map((month, monthIndex) => {
    const key = `${year}-${String(monthIndex + 1).padStart(2, "0")}`;
    const match = fallbackMonthly.find((m) => m.month === key);
    const rec = round2(match?.received ?? 0);
    return { month, monthIndex, received: rec, expected: 0, total: rec };
  });
}

/** Build sorted holdings with weight % relative to period-end portfolio value. */
export function buildHoldingsAllocation(
  holdings: ReportData["holdings_at_end"],
  periodEndValue: number
): HoldingAllocationRow[] {
  const totalVal =
    periodEndValue > 0 ? periodEndValue : holdings.reduce((sum, h) => sum + h.market_value, 0);
  return [...holdings]
    .sort((a, b) => b.market_value - a.market_value)
    .map((h) => ({
      ticker: h.ticker,
      name: h.name,
      sector: h.sector,
      quantity: h.quantity,
      price: h.price,
      marketValue: h.market_value,
      weightPct: totalVal > 0 ? (h.market_value / totalVal) * 100 : 0,
      currency: h.currency,
    }));
}

/** Build month-on-month and YoY comparison rows for a year, or a single month when `reportMonth` (1-12) is set. */
export function buildMonthOnMonthRows(
  reportYear: number,
  streamPoints: MonthlyStreamPoint[],
  historyMatrix: YearCalendarSummary[],
  reportMonth?: number
): {
  rows: MonthOnMonthRow[];
  totalReceived: number;
  totalExpected: number;
  grandTotal: number;
  totalYoyPct: string;
} {
  const prevYearHistory = historyMatrix.find((row) => row.year === reportYear - 1);
  const allRows: MonthOnMonthRow[] = streamPoints.map((point, idx) => {
    const prevTotal =
      idx === 0 ? (prevYearHistory?.months[11]?.total ?? 0) : streamPoints[idx - 1].total;
    const hasPrev = idx > 0 || Boolean(prevYearHistory);
    const delta = hasPrev ? round2(point.total - prevTotal) : null;
    const momPct = hasPrev ? formatPctDelta(point.total, prevTotal) : "-";
    const prevYearSameMonth = prevYearHistory?.months[idx]?.total ?? 0;
    const yoyPct = prevYearHistory ? formatPctDelta(point.total, prevYearSameMonth) : "-";
    return {
      label: `${point.month} ${reportYear}`,
      monthIndex: idx,
      received: point.received,
      expected: point.expected,
      total: point.total,
      delta,
      momPct,
      yoyPct,
    };
  });
  const monthIdx =
    reportMonth !== undefined && reportMonth >= 1 && reportMonth <= 12 ? reportMonth - 1 : null;
  const rows = monthIdx !== null && allRows[monthIdx] ? [allRows[monthIdx]] : allRows;
  const totalReceived = round2(rows.reduce((sum, r) => sum + r.received, 0));
  const totalExpected = round2(rows.reduce((sum, r) => sum + r.expected, 0));
  const grandTotal = round2(totalReceived + totalExpected);
  const totalYoyPct =
    monthIdx !== null
      ? (rows[0]?.yoyPct ?? "-")
      : prevYearHistory
      ? formatPctDelta(grandTotal, prevYearHistory.annualTotal)
      : "-";
  return { rows, totalReceived, totalExpected, grandTotal, totalYoyPct };
}

/** Filter received dividends from years strictly before `reportYear`, newest first. */
export function buildPreviousYearPayouts(
  reportYear: number,
  received: ApiDividendItem[] = []
): ApiDividendItem[] {
  return received
    .filter((item) => {
      const ym = parseYearMonth(dividendDateString(item));
      return ym !== null && ym.year < reportYear;
    })
    .sort((a, b) => dividendDateString(b).localeCompare(dividendDateString(a)));
}

/** Build a year-by-month dividend calendar matrix sorted newest year first. */
export function buildDividendHistoryMatrix(
  received: ApiDividendItem[] = [],
  expected: ApiDividendItem[] = []
): YearCalendarSummary[] {
  interface Bucket {
    months: { received: number; expected: number; total: number }[];
    payoutCount: number;
    byTicker: Map<string, number>;
  }
  const buckets = new Map<number, Bucket>();
  const getBucket = (year: number): Bucket => {
    let bucket = buckets.get(year);
    if (!bucket) {
      bucket = {
        months: Array.from({ length: 12 }, () => ({ received: 0, expected: 0, total: 0 })),
        payoutCount: 0,
        byTicker: new Map(),
      };
      buckets.set(year, bucket);
    }
    return bucket;
  };

  for (const item of received) {
    const ym = parseYearMonth(dividendDateString(item));
    if (!ym) continue;
    const amt = item.amount || 0;
    const bucket = getBucket(ym.year);
    bucket.months[ym.monthIndex].received += amt;
    bucket.months[ym.monthIndex].total += amt;
    bucket.payoutCount += 1;
    bucket.byTicker.set(item.ticker, (bucket.byTicker.get(item.ticker) ?? 0) + amt);
  }

  for (const item of expected) {
    const ym = parseYearMonth(dividendDateString(item));
    if (!ym) continue;
    const amt = item.amount || 0;
    const bucket = getBucket(ym.year);
    bucket.months[ym.monthIndex].expected += amt;
    bucket.months[ym.monthIndex].total += amt;
  }

  return Array.from(buckets.entries())
    .sort((a, b) => b[0] - a[0])
    .map(([year, bucket]) => {
      let annualReceived = 0;
      let annualExpected = 0;
      let activeMonths = 0;
      for (const m of bucket.months) {
        m.received = round2(m.received);
        m.expected = round2(m.expected);
        m.total = round2(m.total);
        annualReceived += m.received;
        annualExpected += m.expected;
        if (m.total > 0) activeMonths += 1;
      }
      const topPayers = Array.from(bucket.byTicker.entries())
        .sort((a, b) => b[1] - a[1])
        .slice(0, 4)
        .map(([ticker, amt]) => `${ticker} (${money(amt)})`);
      return {
        year,
        months: bucket.months,
        annualReceived: round2(annualReceived),
        annualExpected: round2(annualExpected),
        annualTotal: round2(annualReceived + annualExpected),
        payoutCount: bucket.payoutCount,
        activeMonths,
        topPayers,
      };
    });
}

function ensureSpace(doc: jsPDF, y: number, neededMm: number): number {
  if (y + neededMm > SAFE_BOTTOM_Y) {
    doc.addPage();
    return MARGIN;
  }
  return y;
}

function drawSectionHeading(doc: jsPDF, title: string, y: number, neededMm = 26): number {
  const nextY = ensureSpace(doc, y, neededMm);
  doc.setFontSize(11);
  doc.setFont("helvetica", "bold");
  doc.setTextColor(0, 0, 0);
  doc.text(title, MARGIN, nextY);
  doc.setFont("helvetica", "normal");
  return nextY + 4;
}

/** Returns the y after the last autoTable. */
function lastY(doc: jsPDF): number {
  const finalY = (doc as unknown as { lastAutoTable?: { finalY: number } }).lastAutoTable?.finalY;
  return finalY ?? MARGIN;
}

function addImageKeepingRatio(
  doc: jsPDF,
  chart: ChartPng,
  x: number,
  y: number,
  widthMm: number
): number {
  const heightMm = widthMm * (chart.heightPx / Math.max(1, chart.widthPx));
  doc.addImage(chart.dataUrl, "PNG", x, y, widthMm, heightMm);
  return heightMm;
}

export interface ReportPdfOptions {
  detailed: boolean;
  appVersion?: string;
  logoDataUrl?: string;
  reportYear?: number;
  reportMonth?: number;
  receivedDividends?: ApiDividendItem[];
  expectedDividends?: ApiDividendItem[];
  sectorChart?: ChartPng;
  countryChart?: ChartPng;
  monthlyChart?: ChartPng;
}

export function buildReportPdf(report: ReportData, options: ReportPdfOptions): jsPDF {
  const doc = new jsPDF();
  const reportYear = options.reportYear ?? (Number(report.period.slice(0, 4)) || new Date().getFullYear());
  const parsedMonth = report.period.length >= 7 ? Number(report.period.slice(5, 7)) : undefined;
  const reportMonth =
    options.reportMonth ?? (parsedMonth && parsedMonth >= 1 && parsedMonth <= 12 ? parsedMonth : undefined);
  const scopeLabel = reportMonth ? report.period_label : String(reportYear);
  const receivedDividends = options.receivedDividends ?? [];
  const expectedDividends = options.expectedDividends ?? [];
  const streamPoints = resolveMonthlyStreamData(
    reportYear,
    receivedDividends,
    expectedDividends,
    report.monthly_dividends
  );
  const historyMatrix = buildDividendHistoryMatrix(receivedDividends, expectedDividends);

  // --- Header ---
  const logoSizeMm = 14;
  const headerX = options.logoDataUrl ? MARGIN + logoSizeMm + 4 : MARGIN;
  if (options.logoDataUrl) {
    doc.addImage(options.logoDataUrl, "PNG", MARGIN, MARGIN - 1, logoSizeMm, logoSizeMm);
  }
  doc.setFontSize(16);
  doc.setFont("helvetica", "bold");
  doc.text("DivYield - Portfolio Report", headerX, MARGIN + 4);
  doc.setFontSize(12);
  doc.setFont("helvetica", "normal");
  doc.text(report.period_label, headerX, MARGIN + 11);
  doc.setFontSize(8);
  doc.setTextColor(100, 100, 100);
  doc.text(`Generated ${new Date(report.as_of).toLocaleString()}`, headerX, MARGIN + 17);

  const coverageNote =
    report.coverage === "exact"
      ? "Valuations captured from a daily portfolio snapshot."
      : "Historic valuations are approximate (transaction replay using latest prices).";
  doc.text(coverageNote, headerX, MARGIN + 22);
  doc.setTextColor(0, 0, 0);
  doc.setFontSize(10);

  let y = MARGIN + 26;

  // --- Summary grid (label/value pairs in two columns) ---
  const s = report.summary;
  const stats: [string, number][] = [
    ["Value at period end", s.value_at_period_end],
    ["Deposits", s.deposits],
    ["Withdrawals", s.withdrawals],
    ["Buys", s.buys],
    ["Sells", s.sells],
    ["Fees", s.fees],
    ["Dividends received", s.dividends_received],
    ["Interest received", s.interest_received],
  ];
  const rows: string[][] = [];
  for (let i = 0; i < stats.length; i += 2) {
    const left = stats[i];
    const right = stats[i + 1];
    rows.push([
      left[0],
      money(left[1]),
      right ? right[0] : "",
      right ? money(right[1]) : "",
    ]);
  }
  autoTable(doc, {
    startY: y,
    margin: { left: MARGIN, right: MARGIN },
    theme: "grid",
    head: [["Summary", "Amount", "Summary", "Amount"]],
    body: rows,
    styles: { fontSize: 8, cellPadding: 1.5 },
    headStyles: { fillColor: [79, 70, 229], fontSize: 8 },
    columnStyles: {
      0: { fontStyle: "bold", cellWidth: 45 },
      1: { halign: "right", cellWidth: 46 },
      2: { fontStyle: "bold", cellWidth: 45 },
      3: { halign: "right", cellWidth: 46 },
    },
  });
  y = lastY(doc) + 8;

  // --- Portfolio Allocation & Diversification ---
  const d = report.diversification;
  y = drawSectionHeading(
    doc,
    `Portfolio Allocation & Diversification - ${d.holding_count} holdings, top-5 weight ${money(d.top_5_weight)}%, HHI ${money(d.hhi)}`,
    y,
    56
  );

  if (options.sectorChart && options.countryChart) {
    const half = (CONTENT_WIDTH - 6) / 2;
    const expectedH = half * (options.sectorChart.heightPx / Math.max(1, options.sectorChart.widthPx));
    y = ensureSpace(doc, y, expectedH + 6);
    const sectorH = addImageKeepingRatio(doc, options.sectorChart, MARGIN, y, half);
    const countryH = addImageKeepingRatio(
      doc,
      options.countryChart,
      MARGIN + half + 6,
      y,
      half
    );
    y += Math.max(sectorH, countryH) + 6;
  }

  // --- Holdings by sector & country (Detailed only) ---
  if (options.detailed) {
    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN, bottom: 20 },
      theme: "striped",
      head: [["Sector", "Value", "Weight %", "Holdings"]],
      body: d.by_sector.map((group) => [
        group.name,
        money(group.value),
        money(group.weight),
        group.holdings.join(", "),
      ]),
      styles: { fontSize: 8, cellPadding: 1.5 },
      headStyles: { fillColor: [79, 70, 229], fontSize: 8 },
      columnStyles: {
        0: { cellWidth: 42 },
        1: { halign: "right", cellWidth: 28 },
        2: { halign: "right", cellWidth: 20 },
        3: { cellWidth: 92 },
      },
    });
    y = lastY(doc) + 8;

    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN, bottom: 20 },
      theme: "striped",
      head: [["Country / Region", "Value", "Weight %", "Holdings"]],
      body: d.by_country.map((group) => [
        group.name,
        money(group.value),
        money(group.weight),
        group.holdings.join(", "),
      ]),
      styles: { fontSize: 8, cellPadding: 1.5 },
      headStyles: { fillColor: [79, 70, 229], fontSize: 8 },
      columnStyles: {
        0: { cellWidth: 42 },
        1: { halign: "right", cellWidth: 28 },
        2: { halign: "right", cellWidth: 20 },
        3: { cellWidth: 92 },
      },
    });
    y = lastY(doc) + 8;

    // --- Portfolio Allocation by Holding (Detailed only) ---
    const holdingsAlloc = buildHoldingsAllocation(report.holdings_at_end, s.value_at_period_end);
    if (holdingsAlloc.length > 0) {
      y = drawSectionHeading(doc, "Portfolio Allocation by Holding", y, 28);
      autoTable(doc, {
        startY: y,
        margin: { left: MARGIN, right: MARGIN, bottom: 20 },
        theme: "striped",
        head: [["Ticker", "Company", "Sector", "Qty", "Price", "Value", "Weight %"]],
        body: holdingsAlloc.map((h) => [
          h.ticker,
          h.name,
          h.sector,
          h.quantity.toFixed(2),
          money(h.price),
          money(h.marketValue),
          money(h.weightPct),
        ]),
        styles: { fontSize: 7, cellPadding: 1.2 },
        headStyles: { fillColor: [79, 70, 229], fontSize: 7 },
        columnStyles: {
          0: { fontStyle: "bold", cellWidth: 22 },
          1: { cellWidth: 52 },
          2: { cellWidth: 34 },
          3: { halign: "right", cellWidth: 18 },
          4: { halign: "right", cellWidth: 18 },
          5: { halign: "right", cellWidth: 22 },
          6: { halign: "right", cellWidth: 16 },
        },
      });
      y = lastY(doc) + 8;
    }
  }

  // --- Monthly Dividend Stream (Chart) ---
  const momReport = buildMonthOnMonthRows(reportYear, streamPoints, historyMatrix, reportMonth);
  if (options.monthlyChart) {
    const chartH =
      CONTENT_WIDTH * (options.monthlyChart.heightPx / Math.max(1, options.monthlyChart.widthPx));
    const streamLabel =
      momReport.totalExpected > 0
        ? `Monthly Dividend Stream (${scopeLabel}) - Received: ${money(momReport.totalReceived)} | Forecast: ${money(momReport.totalExpected)}`
        : `Monthly Dividend Stream (${scopeLabel}) - Received: ${money(momReport.totalReceived)}`;
    y = drawSectionHeading(doc, streamLabel, y, chartH + 14);
    const renderedH = addImageKeepingRatio(doc, options.monthlyChart, MARGIN, y, CONTENT_WIDTH);
    y += renderedH + 8;
  }

  // --- Month-on-Month Dividend Report ---
  y = drawSectionHeading(doc, `Month-on-Month Dividend Report (${scopeLabel})`, y, 40);
  const momRows: string[][] = momReport.rows.map((row) => [
    row.label,
    money(row.received),
    money(row.expected),
    money(row.total),
    row.delta === null ? "-" : signedMoney(row.delta),
    row.momPct,
    row.yoyPct,
  ]);
  if (!reportMonth) {
    momRows.push([
      "Total",
      money(momReport.totalReceived),
      money(momReport.totalExpected),
      money(momReport.grandTotal),
      "-",
      "-",
      momReport.totalYoyPct,
    ]);
  }
  autoTable(doc, {
    startY: y,
    margin: { left: MARGIN, right: MARGIN, bottom: 20 },
    theme: "striped",
    head: [
      [
        "Month",
        "Received",
        "Forecast",
        "Total",
        "MoM Change",
        "MoM %",
        `YoY vs ${reportYear - 1}`,
      ],
    ],
    body: momRows,
    styles: { fontSize: 7.5, cellPadding: 1.3 },
    headStyles: { fillColor: [79, 70, 229], fontSize: 7.5 },
    columnStyles: {
      0: { fontStyle: "bold", cellWidth: 24 },
      1: { halign: "right", cellWidth: 26 },
      2: { halign: "right", cellWidth: 26 },
      3: { halign: "right", fontStyle: "bold", cellWidth: 26 },
      4: { halign: "right", cellWidth: 28 },
      5: { halign: "right", cellWidth: 24 },
      6: { halign: "right", cellWidth: 28 },
    },
    didParseCell: (hookData) => {
      if (
        !reportMonth &&
        hookData.section === "body" &&
        hookData.row.index === momRows.length - 1
      ) {
        hookData.cell.styles.fontStyle = "bold";
      }
    },
  });
  y = lastY(doc) + 8;

  // --- Dividend Calendar Matrix (All Years) ---
  if (historyMatrix.length > 0) {
    y = drawSectionHeading(doc, "Dividend Calendar Matrix (All Years)", y, 36);
    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN, bottom: 20 },
      theme: "grid",
      head: [["Year", ...SHORT_MONTHS, "Total"]],
      body: historyMatrix.map((row) => [
        String(row.year),
        ...row.months.map((m) => (m.total > 0 ? m.total.toFixed(0) : "-")),
        money(row.annualTotal),
      ]),
      styles: { fontSize: 6.5, cellPadding: 1.1 },
      headStyles: { fillColor: [79, 70, 229], fontSize: 6.5 },
      columnStyles: {
        0: { fontStyle: "bold", cellWidth: 13 },
        1: { halign: "right", cellWidth: 12.2 },
        2: { halign: "right", cellWidth: 12.2 },
        3: { halign: "right", cellWidth: 12.2 },
        4: { halign: "right", cellWidth: 12.2 },
        5: { halign: "right", cellWidth: 12.2 },
        6: { halign: "right", cellWidth: 12.2 },
        7: { halign: "right", cellWidth: 12.2 },
        8: { halign: "right", cellWidth: 12.2 },
        9: { halign: "right", cellWidth: 12.2 },
        10: { halign: "right", cellWidth: 12.2 },
        11: { halign: "right", cellWidth: 12.2 },
        12: { halign: "right", cellWidth: 12.2 },
        13: { halign: "right", fontStyle: "bold", cellWidth: 22.6 },
      },
    });
    y = lastY(doc) + 8;

    const previousYears = historyMatrix.filter((row) => row.year < reportYear);
    if (options.detailed && previousYears.length > 0) {
      y = drawSectionHeading(doc, "Previous Years Dividend Calendar Summary", y, 30);
      autoTable(doc, {
        startY: y,
        margin: { left: MARGIN, right: MARGIN, bottom: 20 },
        theme: "striped",
        head: [["Year", "Payouts", "Active Months", "Total Received", "Top Dividend Payers"]],
        body: previousYears.map((row) => [
          String(row.year),
          String(row.payoutCount),
          `${row.activeMonths} / 12`,
          money(row.annualReceived),
          row.topPayers.join(", "),
        ]),
        styles: { fontSize: 7.5, cellPadding: 1.4 },
        headStyles: { fillColor: [79, 70, 229], fontSize: 7.5 },
        columnStyles: {
          0: { fontStyle: "bold", cellWidth: 16 },
          1: { halign: "right", cellWidth: 20 },
          2: { halign: "right", cellWidth: 26 },
          3: { halign: "right", fontStyle: "bold", cellWidth: 30 },
          4: { cellWidth: 90 },
        },
      });
      y = lastY(doc) + 8;
    }
  }

  // --- Detailed tables ---
  if (options.detailed) {
    y = drawSectionHeading(doc, `Transactions (${report.period})`, y, 26);
    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN, bottom: 20 },
      theme: "striped",
      head: [["Date", "Type", "Ticker", "Qty", "Price", "Amount", "Fees", "Currency", "Notes"]],
      body: report.transactions.map((txn) => [
        txn.date,
        txn.type,
        txn.ticker ?? "",
        txn.quantity === 0 ? "" : String(txn.quantity),
        txn.price === 0 ? "" : money(txn.price),
        money(txn.amount),
        txn.fees === 0 ? "" : money(txn.fees),
        txn.currency,
        txn.notes ?? "",
      ]),
      styles: { fontSize: 7, cellPadding: 1.2 },
      headStyles: { fillColor: [79, 70, 229], fontSize: 7 },
    });
    y = lastY(doc) + 8;

    y = drawSectionHeading(doc, `Dividends Received (${report.period})`, y, 26);
    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN, bottom: 20 },
      theme: "striped",
      head: [["Payment date", "Ticker", "Amount", "Currency"]],
      body: report.dividends.map((div) => [
        div.payment_date,
        div.ticker,
        money(div.amount),
        div.currency,
      ]),
      styles: { fontSize: 7, cellPadding: 1.2 },
      headStyles: { fillColor: [79, 70, 229], fontSize: 7 },
      columnStyles: { 2: { halign: "right" } },
    });
    y = lastY(doc) + 8;

    const priorPayouts = buildPreviousYearPayouts(reportYear, receivedDividends);
    if (priorPayouts.length > 0) {
      y = drawSectionHeading(doc, `Previous Years Dividend Calendar Payouts (< ${reportYear})`, y, 26);
      autoTable(doc, {
        startY: y,
        margin: { left: MARGIN, right: MARGIN, bottom: 20 },
        theme: "striped",
        head: [["Payment date", "Ticker", "Company", "Amount", "Currency"]],
        body: priorPayouts.map((div) => [
          dividendDateString(div).slice(0, 10),
          div.ticker,
          div.company_name ?? div.ticker,
          money(div.amount),
          div.currency,
        ]),
        styles: { fontSize: 6.5, cellPadding: 1.0 },
        headStyles: { fillColor: [79, 70, 229], fontSize: 6.5 },
        columnStyles: { 3: { halign: "right" } },
      });
      y = lastY(doc) + 8;
    }
  }

  // --- Missing history note ---
  if (report.missing_history.length > 0) {
    if (y > 250) {
      doc.addPage();
      y = MARGIN;
    }
    doc.setFontSize(8);
    doc.setTextColor(150, 60, 60);
    doc.text(
      `No transaction history for: ${report.missing_history.join(", ")}. These holdings are excluded from the period-end valuation.`,
      MARGIN,
      y,
      { maxWidth: CONTENT_WIDTH }
    );
  }

  // --- Footer ---
  const pageCount = doc.getNumberOfPages();
  const versionLabel = options.appVersion ? `DivYield v${options.appVersion} | ` : "DivYield | ";
  for (let page = 1; page <= pageCount; page += 1) {
    doc.setPage(page);
    doc.setFontSize(7);
    doc.setTextColor(140, 140, 140);
    doc.text(versionLabel, MARGIN, 292);
    const linkX = MARGIN + doc.getTextWidth(versionLabel);
    doc.setTextColor(79, 70, 229);
    doc.textWithLink(REPORT_GITHUB_URL, linkX, 292, { url: REPORT_GITHUB_URL });
    doc.setTextColor(140, 140, 140);
    doc.text(
      `DivYield report ${report.period} - page ${page}/${pageCount}`,
      PAGE_WIDTH - MARGIN,
      292,
      { align: "right" }
    );
  }

  return doc;
}

export function reportPdfFilename(report: ReportData): string {
  return `divyield-report-${report.period}.pdf`;
}
