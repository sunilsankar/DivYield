// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Holding } from "../../types";
import { ClosedPosition } from "../../lib/api";
import { HoldingsView } from "./HoldingsView";

afterEach(() => cleanup());

const OPEN_HOLDINGS: Holding[] = [
  {
    id: 1,
    ticker: "AAPL",
    name: "Apple Inc.",
    shares: 10,
    avgPrice: 150,
    currentPrice: 200,
    marketValue: 2000,
    unrealizedGain: 500,
    unrealizedGainPercent: 33.33,
    annualDividend: 10,
    dividendYield: 0.5,
    sector: "Technology",
    currency: "USD",
  },
];

const CLOSED_POSITIONS: ClosedPosition[] = [
  {
    ticker: "MSFT",
    name: "Microsoft Corp.",
    shares: 0,
    average_buy_price: 300,
    average_sell_price: 360,
    cost_basis: 3000,
    realized_pnl: 600,
    realized_pnl_percent: 20,
    currency: "USD",
    closed_at: "2026-10-15T12:00:00Z",
  },
  {
    ticker: "UNKNOWN",
    name: "Missing Sell Price Co",
    shares: 0,
    average_buy_price: 50,
    average_sell_price: null,
    cost_basis: 500,
    realized_pnl: null,
    realized_pnl_percent: null,
    currency: "EUR",
    closed_at: null,
  },
];

describe("HoldingsView", () => {
  it("shows closed positions immediately in their own section when switched on", () => {
    render(<HoldingsView holdings={OPEN_HOLDINGS} closedPositions={CLOSED_POSITIONS} />);

    expect(screen.getByText("1 open position")).toBeInTheDocument();
    expect(screen.queryByText("MSFT")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Show Closed Positions \(2\)/i }));

    expect(screen.getByText("1 open position · 2 closed positions")).toBeInTheDocument();
    expect(screen.getByText("Closed Positions (2)")).toBeInTheDocument();
    expect(screen.getByText("MSFT")).toBeInTheDocument();
    expect(screen.getByText("+20.00%")).toBeInTheDocument();
    expect(screen.getByText("2026-10-15")).toBeInTheDocument();
    expect(screen.getByText("UNKNOWN")).toBeInTheDocument();
  });

  it("filters closed positions with the search input", () => {
    render(<HoldingsView holdings={OPEN_HOLDINGS} closedPositions={CLOSED_POSITIONS} />);
    fireEvent.click(screen.getByRole("button", { name: /Show Closed Positions/i }));

    const input = screen.getByPlaceholderText("Filter holdings...");
    fireEvent.change(input, { target: { value: "MSFT" } });

    expect(screen.getByText("Closed Positions (1)")).toBeInTheDocument();
    expect(screen.getByText("MSFT")).toBeInTheDocument();
    expect(screen.queryByText("UNKNOWN")).not.toBeInTheDocument();
  });
});
