// Client-side PDF report via jsPDF + jspdf-autotable.
// Charts are Recharts SVGs rasterized to PNG by the view and passed in.
// Canvas rendering is unavailable in jsdom, so this module is verified manually.

import { jsPDF } from "jspdf";
import autoTable from "jspdf-autotable";
import { ReportData } from "../types";

export interface ChartPng {
  dataUrl: string;
  /** CSS pixel size of the source chart; used to keep aspect ratio. */
  widthPx: number;
  heightPx: number;
}

function money(value: number): string {
  return value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

/** Serialize an SVG element's markup and rasterize it on a canvas. */
export async function svgToPngDataUrl(svg: SVGSVGElement, scale = 2): Promise<string> {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const markup = new XMLSerializer().serializeToString(clone);
  const encoded = btoa(unescape(encodeURIComponent(markup)));

  const image = new Image();
  image.src = `data:image/svg+xml;base64,${encoded}`;
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("Failed to render chart for export"));
  });

  const width = Math.max(1, image.width || 800) * scale;
  const height = Math.max(1, image.height || 400) * scale;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, width, height);
  ctx.drawImage(image, 0, 0, width, height);
  return canvas.toDataURL("image/png");
}

const MARGIN = 14;
const PAGE_WIDTH = 210;
const CONTENT_WIDTH = PAGE_WIDTH - MARGIN * 2;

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
  sectorChart?: ChartPng;
  countryChart?: ChartPng;
  monthlyChart?: ChartPng;
}

export function buildReportPdf(report: ReportData, options: ReportPdfOptions): jsPDF {
  const doc = new jsPDF();

  // --- Header ---
  doc.setFontSize(16);
  doc.setFont("helvetica", "bold");
  doc.text("Dividend Explorer - Portfolio Report", MARGIN, MARGIN + 4);
  doc.setFontSize(12);
  doc.setFont("helvetica", "normal");
  doc.text(report.period_label, MARGIN, MARGIN + 11);
  doc.setFontSize(8);
  doc.setTextColor(100, 100, 100);
  doc.text(`Generated ${new Date(report.as_of).toLocaleString()}`, MARGIN, MARGIN + 17);

  const coverageNote =
    report.coverage === "exact"
      ? "Valuations captured from a daily portfolio snapshot."
      : "Historic valuations are approximate (transaction replay using latest prices).";
  doc.text(coverageNote, MARGIN, MARGIN + 22);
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

  // --- Diversification summary ---
  const d = report.diversification;
  doc.setFontSize(11);
  doc.setFont("helvetica", "bold");
  doc.text(
    `Diversification - ${d.holding_count} holdings, top-5 weight ${money(d.top_5_weight)}%, HHI ${money(d.hhi)}`,
    MARGIN,
    y
  );
  y += 4;

  // --- Charts ---
  if (options.sectorChart && options.countryChart) {
    const half = (CONTENT_WIDTH - 6) / 2;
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

  if (options.monthlyChart) {
    if (y > 200) {
      doc.addPage();
      y = MARGIN;
    }
    const h = addImageKeepingRatio(doc, options.monthlyChart, MARGIN, y, CONTENT_WIDTH);
    y += h + 8;
  }

  // --- Holdings by sector ---
  autoTable(doc, {
    startY: y,
    margin: { left: MARGIN, right: MARGIN },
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

  // --- Holdings by country ---
  autoTable(doc, {
    startY: y,
    margin: { left: MARGIN, right: MARGIN },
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

  // --- Detailed tables ---
  if (options.detailed) {
    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN },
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

    autoTable(doc, {
      startY: y,
      margin: { left: MARGIN, right: MARGIN },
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

  // --- Footer page numbers ---
  const pageCount = doc.getNumberOfPages();
  for (let page = 1; page <= pageCount; page += 1) {
    doc.setPage(page);
    doc.setFontSize(7);
    doc.setTextColor(140, 140, 140);
    doc.text(
      `Dividend Explorer report ${report.period} - page ${page}/${pageCount}`,
      PAGE_WIDTH / 2,
      292,
      { align: "center" }
    );
  }

  return doc;
}

export function reportPdfFilename(report: ReportData): string {
  return `dividend-explorer-report-${report.period}.pdf`;
}
