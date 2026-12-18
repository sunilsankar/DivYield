import { describe, expect, it } from "vitest";
import { ApiDividendItem, ReportData } from "../types";
import {
  buildDividendHistoryMatrix,
  buildMonthlyDividendStreamData,
  buildReportPdf,
  REPORT_GITHUB_URL,
} from "./reportPdf";

const ICON_PNG_DATA_URL =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

const SAMPLE_REPORT: ReportData = {
  period: "2026-11",
  period_label: "November 2026",
  as_of: "2026-11-30T12:00:00Z",
  coverage: "exact",
  missing_history: [],
  summary: {
    value_at_period_end: 10000,
    deposits: 500,
    withdrawals: 0,
    buys: 500,
    sells: 0,
    fees: 1,
    dividends_received: 25,
    interest_received: 2,
  },
  dividends: [{ ticker: "AAPL", payment_date: "2026-11-15", amount: 25, currency: "USD" }],
  transactions: [],
  holdings_at_end: [
    {
      ticker: "AAPL",
      name: "Apple Inc.",
      quantity: 50,
      price: 200,
      market_value: 10000,
      sector: "Technology",
      currency: "USD",
    },
  ],
  diversification: {
    by_sector: [{ name: "Technology", value: 10000, weight: 100, holdings: ["AAPL"] }],
    by_country: [{ name: "United States", value: 10000, weight: 100, holdings: ["AAPL"] }],
    top_5_weight: 100,
    hhi: 10000,
    holding_count: 1,
  },
  monthly_dividends: [{ month: "2026-11", received: 25 }],
};

const RECEIVED_DIVIDENDS: ApiDividendItem[] = [
  {
    id: 1,
    ticker: "MSFT",
    company_name: "Microsoft",
    payment_date: "2024-06-15",
    amount: 18,
    currency: "USD",
    source: "TRADING212",
    status: "RECEIVED",
  },
  {
    id: 2,
    ticker: "AAPL",
    company_name: "Apple Inc.",
    payment_date: "2025-11-15",
    amount: 20,
    currency: "USD",
    source: "TRADING212",
    status: "RECEIVED",
  },
  {
    id: 3,
    ticker: "AAPL",
    company_name: "Apple Inc.",
    payment_date: "2025-12-20",
    amount: 15,
    currency: "USD",
    source: "TRADING212",
    status: "RECEIVED",
  },
  {
    id: 4,
    ticker: "AAPL",
    company_name: "Apple Inc.",
    payment_date: "2026-11-15",
    amount: 25,
    currency: "USD",
    source: "TRADING212",
    status: "RECEIVED",
  },
];

const EXPECTED_DIVIDENDS: ApiDividendItem[] = [
  {
    id: 5,
    ticker: "MSFT",
    company_name: "Microsoft",
    payment_date: "2026-12-10",
    amount: 30,
    currency: "USD",
    source: "YAHOO",
    status: "EXPECTED",
  },
];

describe("buildMonthlyDividendStreamData", () => {
  it("builds 12 monthly buckets with received and forecast amounts for the year", () => {
    const stream = buildMonthlyDividendStreamData(2026, RECEIVED_DIVIDENDS, EXPECTED_DIVIDENDS);
    expect(stream).toHaveLength(12);
    expect(stream[10]).toEqual({ month: "Nov", monthIndex: 10, received: 25, expected: 0, total: 25 });
    expect(stream[11]).toEqual({ month: "Dec", monthIndex: 11, received: 0, expected: 30, total: 30 });
  });
});

describe("buildDividendHistoryMatrix", () => {
  it("aggregates prior and current years sorted newest first with top payers", () => {
    const matrix = buildDividendHistoryMatrix(RECEIVED_DIVIDENDS, EXPECTED_DIVIDENDS);
    expect(matrix.map((row) => row.year)).toEqual([2026, 2025, 2024]);
    expect(matrix[0].annualReceived).toBe(25);
    expect(matrix[0].annualExpected).toBe(30);
    expect(matrix[1].annualReceived).toBe(35);
    expect(matrix[1].activeMonths).toBe(2);
    expect(matrix[1].topPayers[0]).toContain("AAPL");
    expect(matrix[2].annualReceived).toBe(18);
  });
});

describe("buildReportPdf", () => {
  it("scopes monthly reports to the selected month while including all sections in detailed mode", () => {
    const doc = buildReportPdf(SAMPLE_REPORT, {
      detailed: true,
      appVersion: "0.9.0-7",
      logoDataUrl: ICON_PNG_DATA_URL,
      reportYear: 2026,
      reportMonth: 11,
      receivedDividends: RECEIVED_DIVIDENDS,
      expectedDividends: EXPECTED_DIVIDENDS,
      monthlyChart: { dataUrl: ICON_PNG_DATA_URL, widthPx: 700, heightPx: 280 },
    });
    const pdf = doc.output().replace(/\\\(/g, "(").replace(/\\\)/g, ")");

    expect(pdf).toContain("/Subtype /Image");
    expect(pdf).toContain("Portfolio Allocation by Holding");
    expect(pdf).toContain("Monthly Dividend Stream (November 2026)");
    expect(pdf).toContain("Month-on-Month Dividend Report (November 2026)");
    expect(pdf).toContain("Nov 2026");
    expect(pdf).not.toContain("Jan 2026");
    expect(pdf).toContain("Dividend Calendar Matrix (All Years)");
    expect(pdf).toContain("Previous Years Dividend Calendar Summary");
    expect(pdf).toContain("Previous Years Dividend Calendar Payouts (< 2026)");
    expect(pdf).toContain("DivYield - Portfolio Report");
    expect(pdf).toContain("DivYield v0.9.0-7 | ");
    expect(pdf).toContain(`/URI (${REPORT_GITHUB_URL})`);
    expect(pdf).toContain("DivYield report 2026-11 - page 1/");
  });

  it("shows full-year 12-month stream/MoM in yearly summary mode and omits detailed tables", () => {
    const yearlyReport: ReportData = { ...SAMPLE_REPORT, period: "2026", period_label: "2026" };
    const doc = buildReportPdf(yearlyReport, {
      detailed: false,
      reportYear: 2026,
      receivedDividends: RECEIVED_DIVIDENDS,
      expectedDividends: EXPECTED_DIVIDENDS,
    });
    const pdf = doc.output().replace(/\\\(/g, "(").replace(/\\\)/g, ")");

    expect(pdf).not.toContain("/Subtype /Image");
    expect(pdf).toContain("Month-on-Month Dividend Report (2026)");
    expect(pdf).toContain("Jan 2026");
    expect(pdf).toContain("Dec 2026");
    expect(pdf).toContain("Dividend Calendar Matrix (All Years)");
    expect(pdf).not.toContain("Portfolio Allocation by Holding");
    expect(pdf).not.toContain("Previous Years Dividend Calendar Summary");
    expect(pdf).not.toContain("Previous Years Dividend Calendar Payouts");
    expect(pdf).toContain("DivYield | ");
    expect(pdf).toContain(`/URI (${REPORT_GITHUB_URL})`);
  });
});
