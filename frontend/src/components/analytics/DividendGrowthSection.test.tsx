// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { DividendGrowthResult } from "../../types";
import { DividendGrowthSection } from "./DividendGrowthSection";

globalThis.ResizeObserver ??= class ResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
};

afterEach(() => cleanup());

const SAMPLE_GROWTH: DividendGrowthResult = {
  years: [
    { year: 2025, received_amount: 300, growth_rate_percent: null },
    { year: 2026, received_amount: 360, growth_rate_percent: 20 },
  ],
  cagr_percent: 20,
  dividend_growth_1y_percent: 12.04,
  dividend_growth_5y_percent: 11.25,
  growth_1y_assets_count: 9,
  growth_5y_assets_count: 9,
  yearly_per_share_growth: [
    {
      years_ago: 0,
      year_label: "Last 12M",
      period_start: "2025-12-29",
      period_end: "2026-12-29",
      growth_percent: 12.04,
      asset_count: 9,
    },
    {
      years_ago: 4,
      year_label: "4–5Y Ago",
      period_start: "2021-12-29",
      period_end: "2022-12-29",
      growth_percent: 9.8,
      asset_count: 8,
    },
  ],
  assets_breakdown_5y: [
    {
      bucket: ">11%/year",
      count: 5,
      percentage: 55.6,
      color: "#1f8a8c",
      assets: [
        {
          ticker: "AAPL",
          name: "Apple Inc.",
          growth_percent: 14.2,
          annual_dividend: 120,
          market_value: 2000,
        },
      ],
    },
    {
      bucket: "<3%/year",
      count: 4,
      percentage: 44.4,
      color: "#f97316",
      assets: [],
    },
  ],
  assets_breakdown_1y: [
    {
      bucket: "8-11%/year",
      count: 9,
      percentage: 100,
      color: "#63b3c0",
      assets: [],
    },
  ],
};

const fmtEur = (v: number) => `€${v.toFixed(2)}`;

describe("DividendGrowthSection", () => {
  it("renders 12M and 5Y KPIs, asset breakdown counts, every-year cards, and realized history", () => {
    render(<DividendGrowthSection growth={SAMPLE_GROWTH} formatCurrency={fmtEur} />);

    expect(screen.getByText("Dividend Growth, Last 12 months")).toBeInTheDocument();
    expect(screen.getByText("Dividend Growth, Last 5 years")).toBeInTheDocument();
    expect(screen.getAllByText("+12.04%").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("+11.25%")).toBeInTheDocument();
    expect(screen.getByText("per year")).toBeInTheDocument();

    expect(screen.getByText("5, >11%/year")).toBeInTheDocument();
    expect(screen.getByText("4, <3%/year")).toBeInTheDocument();
    expect(screen.getByText("2026 · Last 12M")).toBeInTheDocument();
    expect(screen.getByText("+12.04% YoY")).toBeInTheDocument();
    expect(screen.getByText("2022 · 4–5Y Ago")).toBeInTheDocument();
    expect(screen.getByText("+9.80% YoY")).toBeInTheDocument();
    expect(screen.getByText("€360.00")).toBeInTheDocument();

    // Clicking a bucket reveals matching holdings
    fireEvent.click(screen.getByRole("button", { name: /5, >11%\/year/i }));
    expect(screen.getByText("AAPL")).toBeInTheDocument();

    // Switching from 5Y / year to Last 12M updates breakdown
    fireEvent.click(screen.getByRole("button", { name: /5Y \/ year/i }));
    expect(screen.getByText("9, 8-11%/year")).toBeInTheDocument();
  });

  it("handles missing source data cleanly without inventing values", () => {
    render(
      <DividendGrowthSection
        growth={{
          years: [],
          cagr_percent: null,
          dividend_growth_1y_percent: null,
          dividend_growth_5y_percent: null,
          growth_1y_assets_count: 0,
          growth_5y_assets_count: 0,
          yearly_per_share_growth: [],
          assets_breakdown_5y: [],
          assets_breakdown_1y: [],
        }}
        formatCurrency={fmtEur}
      />
    );

    expect(screen.getAllByText("—").length).toBe(2);
    expect(
      screen.getByText(/Run Sync Now to load Yahoo 5Y dividend history/i)
    ).toBeInTheDocument();
  });
});
