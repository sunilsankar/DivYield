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
  closed: boolean;
  realizedPnl?: number | null;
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

  const rows = useMemo(() => {
    const total = holdings.reduce((sum, h) => sum + h.marketValue, 0);

    const open: Row[] = holdings.map((h) => {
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
        closed: false,
      };
    });

    // Closed positions are not held any more: they only carry the realised
    // result and the price they were bought at.
    const closed: Row[] = closedPositions.map((p) => ({
      key: `closed-${p.ticker}`,
      ticker: p.ticker,
      name: p.name,
      shares: p.shares,
      growth: p.realized_pnl_percent,
      weight: 0,
      marketValue: 0,
      avgPrice: p.average_buy_price,
      yieldOnCost: 0,
      annualIncome: 0,
      dividendYield: 0,
      currency: p.currency,
      closed: true,
      realizedPnl: p.realized_pnl,
    }));

    return showClosed ? [...open, ...closed] : open;
  }, [holdings, closedPositions, showClosed]);

  const visibleRows = useMemo(() => {
    const needle = search.trim().toLowerCase();
    const filtered = needle
      ? rows.filter(
          (r) =>
            r.ticker.toLowerCase().includes(needle) ||
            r.name.toLowerCase().includes(needle)
        )
      : rows;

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
  }, [rows, search, sortField, sortDirection]);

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
            Show Closed Positions
          </button>
        </div>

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
                    className={`hover:bg-slate-50/80 transition-colors duration-150 ${
                      row.closed ? "bg-slate-50/50 text-slate-500" : ""
                    }`}
                  >
                    {/* Name */}
                    <td className="py-3 px-3">
                      <div className="flex items-center gap-3">
                        <StockLogo ticker={row.ticker} name={row.name} size="md" />
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="font-semibold text-slate-900 text-sm">
                              {row.ticker}
                            </span>
                            {row.closed && (
                              <span className="text-[10px] px-2 py-0.5 bg-slate-200 rounded-full font-medium text-slate-600">
                                Closed
                              </span>
                            )}
                          </div>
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
                      {row.closed ? "-" : percent(row.yieldOnCost)}
                    </td>

                    {/* Annual income */}
                    <td className="py-3 px-3 text-right">
                      <span className="font-bold text-slate-900">
                        {row.closed
                          ? row.realizedPnl === null || row.realizedPnl === undefined
                            ? "-"
                            : formatCurrency(row.realizedPnl, row.currency)
                          : formatCurrency(row.annualIncome, row.currency)}
                      </span>
                      <span className="block text-[11px] text-slate-400">
                        {row.closed ? "Realised" : `Yield ${percent(row.dividendYield)}`}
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
