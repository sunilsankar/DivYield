// Builds the report CSV: one cash-flow table per statement.
// Rows are transactions and received dividends, oldest first.

import { ReportData } from "../types";

function csvCell(value: string | number | null | undefined): string {
  const text = value === null || value === undefined ? "" : String(value);
  if (/[",\n\r]/.test(text)) {
    return `"${text.replace(/"/g, '""')}"`;
  }
  return text;
}

function fmtMoney(value: number): string {
  return value.toFixed(2);
}

export function buildReportCsv(report: ReportData): string {
  const header = [
    "date",
    "type",
    "ticker",
    "quantity",
    "price",
    "amount",
    "fees",
    "currency",
    "notes",
  ];

  const rows: string[][] = [];

  for (const txn of report.transactions) {
    rows.push([
      txn.date,
      txn.type,
      txn.ticker ?? "",
      txn.quantity === 0 ? "" : String(txn.quantity),
      txn.price === 0 ? "" : fmtMoney(txn.price),
      fmtMoney(txn.amount),
      txn.fees === 0 ? "" : fmtMoney(txn.fees),
      txn.currency,
      txn.notes ?? "",
    ]);
  }

  for (const dividend of report.dividends) {
    rows.push([
      dividend.payment_date,
      "DIVIDEND",
      dividend.ticker,
      "",
      "",
      fmtMoney(dividend.amount),
      "",
      dividend.currency,
      "",
    ]);
  }

  // Same period, so both lists share one chronological order.
  rows.sort((a, b) => a[0].localeCompare(b[0]));

  const lines = [header.join(","), ...rows.map((row) => row.map(csvCell).join(","))];
  return lines.join("\r\n");
}

export function reportCsvFilename(report: ReportData): string {
  return `dividend-explorer-report-${report.period}.csv`;
}
