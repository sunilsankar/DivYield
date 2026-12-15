import { describe, it, expect } from "vitest";
import { buildReportCsv, reportCsvFilename } from "./reportCsv";
import { ReportData } from "../types";

function baseReport(): ReportData {
  return {
    period: "2025-01",
    period_label: "January 2025",
    as_of: "2025-02-01T00:00:00Z",
    coverage: "approximate",
    missing_history: [],
    summary: {
      value_at_period_end: 10500,
      deposits: 0,
      withdrawals: 0,
      buys: 10500,
      sells: 0,
      fees: 0,
      dividends_received: 0,
      interest_received: 0,
    },
    dividends: [],
    transactions: [
      {
        date: "2025-01-10",
        type: "BUY",
        ticker: "ASML",
        quantity: 10,
        price: 700,
        amount: 7000,
        fees: 0,
        currency: "EUR",
        notes: null,
      },
    ],
    holdings_at_end: [],
    diversification: {
      by_sector: [],
      by_country: [],
      top_5_weight: 0,
      hhi: 0,
      holding_count: 0,
    },
    monthly_dividends: [],
  };
}

describe("buildReportCsv", () => {
  it("starts with the cash-flow header", () => {
    const csv = buildReportCsv(baseReport());
    const lines = csv.split("\r\n");
    expect(lines[0]).toBe("date,type,ticker,quantity,price,amount,fees,currency,notes");
  });

  it("writes transactions and dividends, sorted by date", () => {
    const report = baseReport();
    report.dividends = [
      { ticker: "ASML", payment_date: "2025-01-05", amount: 12.5, currency: "EUR" },
    ];
    const lines = buildReportCsv(report).split("\r\n");
    expect(lines[1]).toContain("2025-01-05,DIVIDEND,ASML,,,12.50,,EUR,");
    expect(lines[2]).toContain("2025-01-10,BUY,ASML,10,700.00,7000.00,,EUR,");
  });

  it("escapes quotes, commas and newlines in notes", () => {
    const report = baseReport();
    report.transactions[0].notes = 'say "hi", now';
    const lines = buildReportCsv(report).split("\r\n");
    expect(lines[1]).toContain('"say ""hi"", now"');
  });

  it("omits zero quantity and price cells", () => {
    const report = baseReport();
    report.transactions[0].quantity = 0;
    report.transactions[0].price = 0;
    const lines = buildReportCsv(report).split("\r\n");
    expect(lines[1]).toContain("2025-01-10,BUY,ASML,,,");
  });
});

describe("reportCsvFilename", () => {
  it("includes the period", () => {
    expect(reportCsvFilename(baseReport())).toBe("dividend-explorer-report-2025-01.csv");
  });
});
