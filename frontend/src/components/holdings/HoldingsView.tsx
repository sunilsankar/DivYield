import React, { useMemo, useState } from "react";
import { ArrowUpDown, RefreshCw, Search } from "lucide-react";
import { Holding } from "../../types";
import { ClosedPosition } from "../../lib/api";
import { formatCurrency } from "../../lib/utils";
import { StockLogo } from "../ui/StockLogo";

interface HoldingsViewProps {
  holdings: Holding[];
  closedPositions?: ClosedPosition[];
  onTriggerSync?: () => void;
  isSyncing?: boolean;
}

type SortField =
  | "ticker"
  | "shares"
  | "growth"
  | "weight"
  | "marketValue"
  | "avgPrice"
  | "yieldOnCost"
  | "annualIncome";

type SortDirection = "asc" | "desc";

interface Row {
  key: string;
  ticker: string;
  name: string;
  shares: number;
  growth: number | null;
  weight: number;
  marketValue: number;
  avgPrice: number;
  yieldOnCost: number;
  annualIncome: number;
  dividendYield: number;
  currency: string;
}

const percent = (value: number) => `${value.toFixed(2)}%`;

export const HoldingsView: React.FC<HoldingsViewProps> = ({
  holdings,
  closedPositions = [],
  onTriggerSync,
  isSyncing = false,
}) => {
  const [search, setSearch] = useState("");
  const [showClosed, setShowClosed] = useState(false);
  const [sortField, setSortField] = useState<SortField>("marketValue");
  const [sortDirection, setSortDirection] = useState<SortDirection>("desc");

  const openRows = useMemo(() => {
    const total = holdings.reduce((sum, h) => sum + h.marketValue, 0);

    return holdings.map((h): Row => {
      const costBasis = h.shares * h.avgPrice;
      return {
        key: `open-${h.id}`,
        ticker: h.ticker,
        name: h.name,
        shares: h.shares,
        growth: h.unrealizedGainPercent,
        weight: total > 0 ? (h.marketValue / total) * 100 : 0,
        marketValue: h.marketValue,
        avgPrice: h.avgPrice,
        yieldOnCost: costBasis > 0 ? (h.annualDividend / costBasis) * 100 : 0,
        annualIncome: h.annualDividend,
        dividendYield: h.dividendYield,
        currency: h.currency,
      };
    });
  }, [holdings]);

  const visibleRows = useMemo(() => {
    const needle = search.trim().toLowerCase();
    const filtered = needle
      ? openRows.filter(
          (r) =>
            r.ticker.toLowerCase().includes(needle) ||
            r.name.toLowerCase().includes(needle)
        )
      : openRows;

    return filtered.sort((a, b) => {
      if (sortField === "ticker") {
        return sortDirection === "asc"
          ? a.ticker.localeCompare(b.ticker)
          : b.ticker.localeCompare(a.ticker);
      }
      const valA = a[sortField] ?? 0;
      const valB = b[sortField] ?? 0;
      return sortDirection === "asc" ? valA - valB : valB - valA;
    });
  }, [openRows, search, sortField, sortDirection]);

  const filteredClosed = useMemo(() => {
    const needle = search.trim().toLowerCase();
    if (!needle) return closedPositions;
    return closedPositions.filter(
      (p) =>
        p.ticker.toLowerCase().includes(needle) ||
        p.name.toLowerCase().includes(needle)
    );
  }, [closedPositions, search]);

  const handleSort = (field: SortField) => {
    if (sortField === field) {
      setSortDirection((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortField(field);
      setSortDirection("desc");
    }
  };

  const header = (field: SortField, label: string, align: "left" | "right") => (
    <th
      onClick={() => handleSort(field)}
      className={`py-3 px-3 cursor-pointer hover:text-slate-900 select-none ${
        align === "right" ? "text-right" : "text-left"
      }`}
    >
      <div
        className={`flex items-center gap-1 ${
          align === "right" ? "justify-end" : "justify-start"
        }`}
      >
        <span>{label}</span>
        <ArrowUpDown className="w-3 h-3" />
      </div>
    </th>
  );

  return (
    <div className="space-y-4">
      <div className="bg-white rounded-2xl border border-slate-200/80 shadow-sm overflow-hidden">
        {/* Header */}
        <div className="flex items-center justify-between gap-4 px-6 py-4 border-b border-slate-100">
          <div>
            <h2 className="text-xl font-bold text-slate-900 tracking-tight">
              Holdings &amp; Income
            </h2>
            <p className="text-xs text-slate-500 mt-1">
              {holdings.length} open position{holdings.length === 1 ? "" : "s"}
              {showClosed &&
                ` · ${closedPositions.length} closed position${
                  closedPositions.length === 1 ? "" : "s"
                }`}
            </p>
          </div>
          {onTriggerSync && (
            <button
              onClick={onTriggerSync}
              disabled={isSyncing}
              className="px-4 py-2 text-xs font-semibold bg-indigo-600 hover:bg-indigo-700 text-white rounded-xl flex items-center gap-1.5 shadow-sm hover:shadow-md transition-all duration-150 disabled:opacity-75"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${isSyncing ? "animate-spin" : ""}`}
              />
              {isSyncing ? "Syncing..." : "Sync Now"}
            </button>
          )}
        </div>

        {/* Controls */}
        <div className="flex flex-col sm:flex-row items-stretch sm:items-center justify-between gap-3 px-6 py-3 border-b border-slate-100">
          <div className="relative flex-1 max-w-sm">
            <Search className="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-400" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Filter holdings..."
              className="w-full pl-10 pr-4 py-2 bg-slate-50 border border-slate-200 rounded-xl text-xs focus:outline-none focus:ring-2 focus:ring-indigo-500/20 focus:border-indigo-500 transition-all"
            />
          </div>

          <button
            onClick={() => setShowClosed((prev) => !prev)}
            className={`flex items-center gap-2 px-3 py-2 text-xs font-semibold rounded-xl transition-all duration-150 ${
              showClosed
                ? "bg-indigo-600 text-white shadow-xs"
                : "bg-slate-100 hover:bg-slate-200 text-slate-700"
            }`}
          >
            <span
              className={`relative inline-flex h-4 w-7 items-center rounded-full transition-colors ${
                showClosed ? "bg-white/30" : "bg-slate-300"
              }`}
            >
              <span
                className={`inline-block h-3 w-3 transform rounded-full bg-white transition-transform ${
                  showClosed ? "translate-x-3.5" : "translate-x-0.5"
                }`}
              />
            </span>
            Show Closed Positions ({closedPositions.length})
          </button>
        </div>

        {/* Closed Positions (shown above open holdings when switched on) */}
        {showClosed && (
          <div className="border-b border-slate-200/80 bg-slate-50/40">
            <div className="flex items-center justify-between px-6 py-2.5 border-b border-slate-100">
              <span className="text-xs font-bold uppercase tracking-wider text-slate-600">
                Closed Positions ({filteredClosed.length})
              </span>
              <span className="text-[11px] text-slate-400">
                Derived from completed BUY/SELL history
              </span>
            </div>
            {filteredClosed.length === 0 ? (
              <p className="px-6 py-6 text-center text-xs text-slate-400">
                {closedPositions.length === 0
                  ? "No closed positions found in transaction history."
                  : "No closed positions match your filter."}
              </p>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left border-collapse">
                  <thead>
                    <tr className="border-b border-slate-100 text-[11px] font-semibold text-slate-400 uppercase tracking-wider">
                      <th className="py-2.5 px-3">Name</th>
                      <th className="py-2.5 px-3 text-right">Avg Buy Price</th>
                      <th className="py-2.5 px-3 text-right">Avg Sell Price</th>
                      <th className="py-2.5 px-3 text-right">Cost Basis</th>
                      <th className="py-2.5 px-3 text-right">Return %</th>
                      <th className="py-2.5 px-3 text-right">Realised P&amp;L</th>
                      <th className="py-2.5 px-3 text-right">Closed Date</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100 text-xs">
                    {filteredClosed.map((p) => (
                      <tr key={`closed-${p.ticker}`} className="hover:bg-slate-50/80 transition-colors">
                        <td className="py-2.5 px-3">
                          <div className="flex items-center gap-3">
                            <StockLogo ticker={p.ticker} name={p.name} size="md" />
                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5">
                                <span className="font-semibold text-slate-900 text-sm">
                                  {p.ticker}
                                </span>
                                <span className="text-[10px] px-2 py-0.5 bg-slate-200 rounded-full font-medium text-slate-600">
                                  Closed
                                </span>
                              </div>
                              <span className="text-[11px] text-slate-500 block truncate max-w-[150px] sm:max-w-[220px]">
                                {p.name}
                              </span>
                            </div>
                          </div>
                        </td>
                        <td className="py-2.5 px-3 text-right text-slate-700 tabular-nums">
                          {formatCurrency(p.average_buy_price, p.currency)}
                        </td>
                        <td className="py-2.5 px-3 text-right text-slate-700 tabular-nums">
                          {p.average_sell_price === null
                            ? "-"
                            : formatCurrency(p.average_sell_price, p.currency)}
                        </td>
                        <td className="py-2.5 px-3 text-right text-slate-700 tabular-nums">
                          {formatCurrency(p.cost_basis, p.currency)}
                        </td>
                        <td className="py-2.5 px-3 text-right tabular-nums">
                          {p.realized_pnl_percent === null ? (
                            <span className="text-slate-400">-</span>
                          ) : (
                            <span
                              className={`font-semibold ${
                                p.realized_pnl_percent >= 0 ? "text-emerald-700" : "text-rose-700"
                              }`}
                            >
                              {p.realized_pnl_percent >= 0 ? "+" : ""}
                              {percent(p.realized_pnl_percent)}
                            </span>
                          )}
                        </td>
                        <td className="py-2.5 px-3 text-right font-bold tabular-nums">
                          {p.realized_pnl === null ? (
                            <span className="text-slate-400">-</span>
                          ) : (
                            <span
                              className={
                                p.realized_pnl >= 0 ? "text-emerald-700" : "text-rose-700"
                              }
                            >
                              {p.realized_pnl >= 0 ? "+" : ""}
                              {formatCurrency(p.realized_pnl, p.currency)}
                            </span>
                          )}
                        </td>
                        <td className="py-2.5 px-3 text-right text-slate-500 tabular-nums">
                          {p.closed_at ? p.closed_at.slice(0, 10) : "-"}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        )}

        {/* Table */}
        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse">
            <thead>
              <tr className="border-b border-slate-100 text-[11px] font-semibold text-slate-400 uppercase tracking-wider bg-slate-50/50">
                {header("ticker", "Name", "left")}
                {header("shares", "Shares", "right")}
                {header("growth", "Growth %", "right")}
                {header("weight", "Portfolio %", "right")}
                {header("marketValue", "Market Value", "right")}
                {header("avgPrice", "Avg Buy Price", "right")}
                {header("yieldOnCost", "Yield on Cost", "right")}
                {header("annualIncome", "Annual Income", "right")}
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 text-xs">
              {visibleRows.length === 0 ? (
                <tr>
                  <td colSpan={8} className="py-12 text-center text-sm text-slate-400">
                    No holdings match your filter.
                  </td>
                </tr>
              ) : (
                visibleRows.map((row) => (
                  <tr
                    key={row.key}
                    className="hover:bg-slate-50/80 transition-colors duration-150"
                  >
                    {/* Name */}
                    <td className="py-3 px-3">
                      <div className="flex items-center gap-3">
                        <StockLogo ticker={row.ticker} name={row.name} size="md" />
                        <div className="min-w-0">
                          <span className="font-semibold text-slate-900 text-sm">
                            {row.ticker}
                          </span>
                          <span className="text-[11px] text-slate-500 block truncate max-w-[150px] sm:max-w-[220px]">
                            {row.name}
                          </span>
                        </div>
                      </div>
                    </td>

                    {/* Shares */}
                    <td className="py-3 px-3 text-right font-semibold text-slate-900">
                      {row.shares}
                    </td>

                    {/* Growth % */}
                    <td className="py-3 px-3 text-right">
                      {row.growth === null ? (
                        <span className="text-slate-400">-</span>
                      ) : (
                        <span
                          className={`font-semibold ${
                            row.growth >= 0 ? "text-emerald-700" : "text-rose-700"
                          }`}
                        >
                          {row.growth >= 0 ? "+" : ""}
                          {percent(row.growth)}
                        </span>
                      )}
                    </td>

                    {/* Portfolio % */}
                    <td className="py-3 px-3 text-right text-slate-600">
                      {percent(row.weight)}
                    </td>

                    {/* Market value */}
                    <td className="py-3 px-3 text-right font-bold text-slate-900">
                      {formatCurrency(row.marketValue, row.currency)}
                    </td>

                    {/* Avg buy price */}
                    <td className="py-3 px-3 text-right text-slate-700">
                      {formatCurrency(row.avgPrice, row.currency)}
                    </td>

                    {/* Yield on cost */}
                    <td className="py-3 px-3 text-right font-semibold text-indigo-600">
                      {percent(row.yieldOnCost)}
                    </td>

                    {/* Annual income */}
                    <td className="py-3 px-3 text-right">
                      <span className="font-bold text-slate-900">
                        {formatCurrency(row.annualIncome, row.currency)}
                      </span>
                      <span className="block text-[11px] text-slate-400">
                        Yield {percent(row.dividendYield)}
                      </span>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
