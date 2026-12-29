import { useState, useEffect, useMemo } from "react";
import { Navbar } from "./components/layout/Navbar";
import { Sidebar, NavTab } from "./components/layout/Sidebar";
import { StatCards } from "./components/dashboard/StatCards";
import { AllocationChart } from "./components/dashboard/AllocationChart";
import { DividendBarChart } from "./components/dashboard/DividendBarChart";
import { TopHoldings } from "./components/dashboard/TopHoldings";
import { SystemStatusBanner } from "./components/dashboard/SystemStatusBanner";
import { ConnectionsManager } from "./components/settings/ConnectionsManager";
import { TransactionsView } from "./components/transactions/TransactionsView";
import { HoldingsView } from "./components/holdings/HoldingsView";
import { DividendsView } from "./components/dividends/DividendsView";
import { DividendCalendarView } from "./components/dividends/DividendCalendarView";
import { AnalyticsView } from "./components/analytics/AnalyticsView";
import { DiversificationView } from "./components/diversification/DiversificationView";
import { ReportsView } from "./components/reports/ReportsView";
import { IncomePlannerView } from "./components/planner/IncomePlannerView";
import { TaxEstimatorView } from "./components/tax/TaxEstimatorView";
import { DataToolsView } from "./components/data/DataToolsView";
import { LockScreen } from "./components/auth/LockScreen";
import { useBodyScrollLock } from "./hooks/useBodyScrollLock";
import { KeyRound, Wallet, RefreshCw, Sparkles, Trash2, AlertTriangle, FileText, Copy, Check, Lock, ShieldCheck } from "lucide-react";
import {
  HealthStatus,
  Holding,
  MonthlyDividend,
  SectorAllocation,
  ConnectionsResponse,
  PortfolioSummary,
  HoldingItem,
  ApiDividendItem,
  UpdateCheckResult,
  SyncResult,
} from "./types";
import {
  fetchConnections,
  fetchPortfolioSummary,
  fetchHoldings,
  fetchClosedPositions,
  fetchDividends,
  fetchExpectedDividends,
  triggerSync,
  fetchSyncStatus,
  fetchUpdateCheck,
  triggerFactoryReset,
  fetchSecurityStatus,
  setSecurityPassword,
  removeSecurityPassword,
  fetchSyncSettings,
  updateSyncSettings,
  fetchPreferences,
  updatePreferences,
  type ClosedPosition,
} from "./lib/api";
import { getDisplayCurrency, setDisplayCurrency } from "@/lib/utils";

const SECTOR_COLORS = [
  "#3b82f6", // blue
  "#10b981", // emerald
  "#f59e0b", // amber
  "#8b5cf6", // purple
  "#06b6d4", // cyan
  "#ec4899", // pink
  "#f97316", // orange
  "#14b8a6", // teal
  "#6366f1", // indigo
  "#84cc16", // lime
  "#64748b", // slate
];

const MONTH_NAMES = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function calculateSectorAllocations(holdings: Holding[], totalValue: number): SectorAllocation[] {
  if (holdings.length === 0 || totalValue <= 0) return [];
  const sectorMap = new Map<string, number>();
  for (const h of holdings) {
    const sec = h.sector?.trim() || "Unassigned";
    sectorMap.set(sec, (sectorMap.get(sec) || 0) + h.marketValue);
  }
  const sorted = Array.from(sectorMap.entries()).sort((a, b) => b[1] - a[1]);
  return sorted.map(([sector, value], idx) => ({
    sector,
    value,
    percentage: (value / totalValue) * 100,
    color: SECTOR_COLORS[idx % SECTOR_COLORS.length],
  }));
}

function calculateMonthlyDividends(
  received: ApiDividendItem[],
  expected: ApiDividendItem[] = []
): MonthlyDividend[] {
  const currentYear = new Date().getFullYear();
  const yearsWithData = new Set<number>();
  for (const d of received) {
    const dtStr = d.payment_date || d.ex_dividend_date;
    if (dtStr && dtStr.length >= 4) {
      const y = parseInt(dtStr.slice(0, 4), 10);
      if (!isNaN(y)) yearsWithData.add(y);
    }
  }
  for (const d of expected) {
    const dtStr = d.payment_date || d.ex_dividend_date;
    if (dtStr && dtStr.length >= 4) {
      const y = parseInt(dtStr.slice(0, 4), 10);
      if (!isNaN(y)) yearsWithData.add(y);
    }
  }
  const targetYear = yearsWithData.has(currentYear)
    ? currentYear
    : yearsWithData.size > 0
    ? Math.max(...Array.from(yearsWithData))
    : currentYear;

  const months: MonthlyDividend[] = MONTH_NAMES.map((month) => ({
    month,
    received: 0,
    expected: 0,
  }));

  for (const div of received) {
    const dtStr = div.payment_date || div.ex_dividend_date;
    if (!dtStr) continue;
    const d = new Date(dtStr);
    if (!isNaN(d.getTime()) && d.getFullYear() === targetYear) {
      const mIdx = d.getMonth();
      if (mIdx >= 0 && mIdx < 12) {
        months[mIdx].received += div.amount;
      }
    }
  }

  for (const div of expected) {
    const dtStr = div.payment_date || div.ex_dividend_date;
    if (!dtStr) continue;
    const d = new Date(dtStr);
    if (!isNaN(d.getTime()) && d.getFullYear() === targetYear) {
      const mIdx = d.getMonth();
      if (mIdx >= 0 && mIdx < 12) {
        months[mIdx].expected = (months[mIdx].expected || 0) + div.amount;
      }
    }
  }

  return months;
}

export function App() {
  const [currentTab, setCurrentTab] = useState<NavTab>("dashboard");
  const [health, setHealth] = useState<HealthStatus | null>(null);
  const [healthLoading, setHealthLoading] = useState<boolean>(true);
  const [connections, setConnections] = useState<ConnectionsResponse | null>(null);
  const [summary, setSummary] = useState<PortfolioSummary | null>(null);
  // Amounts without their own currency are shown in the account currency.
  useEffect(() => {
    setDisplayCurrency(summary?.currency);
  }, [summary?.currency]);
  const [liveHoldings, setLiveHoldings] = useState<HoldingItem[]>([]);
  const [closedPositions, setClosedPositions] = useState<ClosedPosition[]>([]);
  const [liveDividends, setLiveDividends] = useState<ApiDividendItem[]>([]);
  const [liveExpected, setLiveExpected] = useState<ApiDividendItem[]>([]);
  const [isSyncing, setIsSyncing] = useState<boolean>(false);
  const [lastSyncedText, setLastSyncedText] = useState<string>("Not Synced Yet");
  const [notification, setNotification] = useState<string | null>(null);
  const [syncProgress, setSyncProgress] = useState<{
    currentStep: number;
    totalSteps: number;
    stepMessage: string;
  } | null>(null);
  const [syncFrequency, setSyncFrequency] = useState<string>("manual");
  const [baseCurrency, setBaseCurrency] = useState<string>("EUR");
  const [accountCurrencySource, setAccountCurrencySource] = useState<string>("default");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [isCheckingUpdate, setIsCheckingUpdate] = useState<boolean>(false);
  const [isResetting, setIsResetting] = useState<boolean>(false);
  const [resetModalOpen, setResetModalOpen] = useState<boolean>(false);
  const [resetWipeCredentials, setResetWipeCredentials] = useState<boolean>(true);
  const [diagnosticsEnabled, setDiagnosticsEnabled] = useState<boolean>(false);
  const [diagnosticsLoading, setDiagnosticsLoading] = useState<boolean>(false);
  const [diagnosticsLogPath, setDiagnosticsLogPath] = useState<string>("");
  const [diagnosticsLogExists, setDiagnosticsLogExists] = useState<boolean>(false);
  const [copiedLogPath, setCopiedLogPath] = useState<boolean>(false);
  const [isLocked, setIsLocked] = useState<boolean>(false);
  const [hasPassword, setHasPassword] = useState<boolean>(false);
  const [newPasswordInput, setNewPasswordInput] = useState<string>("");
  const [confirmPasswordInput, setConfirmPasswordInput] = useState<string>("");
  const [currentPasswordInput, setCurrentPasswordInput] = useState<string>("");
  const [passwordStatusMsg, setPasswordStatusMsg] = useState<{ text: string; error?: boolean } | null>(null);
  const [isSettingPassword, setIsSettingPassword] = useState<boolean>(false);

  useBodyScrollLock(resetModalOpen);

  const checkSecurity = async () => {
    try {
      const res = await fetchSecurityStatus();
      setHasPassword(res.is_password_set);
      if (res.is_password_set) {
        setIsLocked(true);
      }
    } catch {
      // API offline or booting
    }
  };

  const handleSetPassword = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newPasswordInput) return;
    if (newPasswordInput !== confirmPasswordInput) {
      setPasswordStatusMsg({ text: "Passwords do not match", error: true });
      return;
    }
    setIsSettingPassword(true);
    setPasswordStatusMsg(null);
    try {
      const res = await setSecurityPassword(newPasswordInput);
      if (res.success) {
        setHasPassword(true);
        setNewPasswordInput("");
        setConfirmPasswordInput("");
        setPasswordStatusMsg({ text: "Password lock enabled successfully" });
      } else {
        setPasswordStatusMsg({ text: res.message || "Failed to set password", error: true });
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to set password";
      setPasswordStatusMsg({ text: msg, error: true });
    } finally {
      setIsSettingPassword(false);
    }
  };

  const handleRemovePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!currentPasswordInput) return;
    setIsSettingPassword(true);
    setPasswordStatusMsg(null);
    try {
      const res = await removeSecurityPassword(currentPasswordInput);
      if (res.success) {
        setHasPassword(false);
        setCurrentPasswordInput("");
        setPasswordStatusMsg({ text: "Password lock removed" });
      } else {
        setPasswordStatusMsg({ text: res.message || "Failed to remove password", error: true });
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to remove password";
      setPasswordStatusMsg({ text: msg, error: true });
    } finally {
      setIsSettingPassword(false);
    }
  };

  const handleFactoryReset = async () => {
    setIsResetting(true);
    try {
      await triggerFactoryReset(resetWipeCredentials);
      setResetModalOpen(false);
      setNotification("System and database successfully reset. Reloading application...");
      setTimeout(() => {
        window.location.reload();
      }, 1000);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Reset failed";
      alert(`Reset error: ${msg}`);
      setIsResetting(false);
    }
  };

  // Health fetch function connecting to the API
  const checkHealth = async () => {
    setHealthLoading(true);
    const start = performance.now();
    try {
      const res = await fetch("/api/v1/health");
      const latencyMs = Math.round(performance.now() - start);
      if (res.ok) {
        const data = await res.json();
        setHealth({ ...data, latencyMs });
      } else {
        setHealth({
          status: "error",
          app: "DivYield",
          database: "error",
          timestamp: new Date().toISOString(),
          latencyMs,
        });
      }
    } catch {
      setHealth({
        status: "error",
        app: "DivYield",
        database: "disconnected",
        timestamp: new Date().toISOString(),
        latencyMs: Math.round(performance.now() - start),
      });
    } finally {
      setHealthLoading(false);
    }
  };

  const loadConnections = async () => {
    try {
      const data = await fetchConnections();
      setConnections(data);
    } catch {
      // API may be offline or starting up
    }
  };

  const loadLiveData = async () => {
    try {
      const [sumRes, holdRes, divRes, expRes, syncRes, closedRes] =
        await Promise.allSettled([
          fetchPortfolioSummary(),
          fetchHoldings(),
          fetchDividends(),
          fetchExpectedDividends(),
          fetchSyncStatus(),
          fetchClosedPositions(),
        ]);

      if (sumRes.status === "fulfilled") setSummary(sumRes.value);
      if (holdRes.status === "fulfilled") setLiveHoldings(holdRes.value.holdings);
      if (closedRes.status === "fulfilled") {
        setClosedPositions(closedRes.value);
      } else {
        // Surface closed positions fetch failure so user knows data is missing
        setNotification("Failed to load closed positions — check API connection");
      }
      if (divRes.status === "fulfilled") setLiveDividends(divRes.value.dividends);
      if (expRes.status === "fulfilled") setLiveExpected(expRes.value.dividends);
      if (syncRes.status === "fulfilled" && syncRes.value.last_synced) {
        const d = new Date(syncRes.value.last_synced);
        setLastSyncedText(`Today, ${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`);
      }
    } catch {
      // API offline or starting up
    }
  };

  useEffect(() => {
    checkHealth();
    checkSecurity();
    loadConnections();
    loadLiveData();
    fetchUpdateCheck().then(setUpdateInfo).catch(() => {});
    fetchSyncSettings()
      .then((s) => {
        if (s?.sync_frequency) setSyncFrequency(s.sync_frequency);
      })
      .catch(() => {});
    fetchPreferences()
      .then((p) => {
        if (p?.base_currency) setBaseCurrency(p.base_currency);
        if (p?.account_currency_source) setAccountCurrencySource(p.account_currency_source);
        if (typeof p?.diagnostics_enabled === "boolean") {
          setDiagnosticsEnabled(p.diagnostics_enabled);
        }
        if (p?.log_path) setDiagnosticsLogPath(p.log_path);
        if (typeof p?.log_exists === "boolean") setDiagnosticsLogExists(p.log_exists);
      })
      .catch(() => {});
    const interval = setInterval(() => {
      checkHealth();
      loadConnections();
      loadLiveData();
    }, 30000);
    return () => clearInterval(interval);
  }, []);

  const handleSyncFrequencyChange = async (newFreq: string) => {
    setSyncFrequency(newFreq);
    try {
      await updateSyncSettings({ sync_frequency: newFreq });
      setNotification(
        newFreq === "daily"
          ? "Daily auto-sync enabled. DivYield will sync daily in the background."
          : "Sync schedule set to manual."
      );
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to update sync frequency";
      setNotification(`Error: ${msg}`);
    }
  };

  const handleBaseCurrencyChange = async (newCurrency: string) => {
    const previous = baseCurrency;
    setBaseCurrency(newCurrency);
    try {
      const p = await updatePreferences({ base_currency: newCurrency });
      setAccountCurrencySource(p.account_currency_source);
      setNotification(
        p.account_currency_source === "trading212"
          ? `Base currency saved as ${p.base_currency}. Trading 212 reports this account in ${p.account_currency}, which is used for its values.`
          : `Base currency saved as ${p.base_currency}.`
      );
      loadLiveData();
    } catch (err: unknown) {
      setBaseCurrency(previous);
      const msg = err instanceof Error ? err.message : "Failed to update base currency";
      setNotification(`Error: ${msg}`);
    }
  };

  const handleToggleDiagnostics = async () => {
    if (diagnosticsLoading) return;
    const next = !diagnosticsEnabled;
    setDiagnosticsLoading(true);
    try {
      const p = await updatePreferences({ diagnostics_enabled: next });
      setDiagnosticsEnabled(Boolean(p.diagnostics_enabled));
      if (p.log_path) setDiagnosticsLogPath(p.log_path);
      if (typeof p.log_exists === "boolean") setDiagnosticsLogExists(p.log_exists);
      checkHealth();
      setNotification(
        p.diagnostics_enabled
          ? `Diagnostic logging enabled. Log path created: ${p.log_path || health?.log_path || "divyield.log"}`
          : "Diagnostic logging disabled."
      );
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to update diagnostic logging setting";
      setNotification(`Error: ${msg}`);
    } finally {
      setDiagnosticsLoading(false);
    }
  };

  const handleCheckUpdate = async () => {
    setIsCheckingUpdate(true);
    try {
      const res = await fetchUpdateCheck(true);
      setUpdateInfo(res);
      if (res.update_available) {
        setNotification(`Update available: ${res.latest_version}. Check the banner above to download.`);
      } else {
        const latest = res.latest_version || (health?.version ? `v${health.version}` : "v1.0.1");
        setNotification(`DivYield is up to date (latest tag: ${latest}).`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to check for updates";
      setNotification(`Update check failed: ${msg}`);
    } finally {
      setIsCheckingUpdate(false);
    }
  };

  // Primary Sync handler calling /api/v1/sync
  const handleSyncNow = async () => {
    if (isSyncing) return;
    setIsSyncing(true);
    setSyncProgress({
      currentStep: 1,
      totalSteps: 8,
      stepMessage: "Starting synchronization...",
    });
    setNotification(null);

    try {
      const res = await triggerSync();
      if (!res.success) {
        setNotification(`Sync notice: ${res.error || res.message || "Sync notice"}`);
        return;
      }

      // The sync runs in the background; poll until it reports back.
      const deadline = Date.now() + 15 * 60 * 1000;
      let result: SyncResult | null = null;
      while (Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 1000));
        const status = await fetchSyncStatus();
        if (status.is_syncing) {
          if (status.current_step && status.total_steps) {
            setSyncProgress({
              currentStep: status.current_step,
              totalSteps: status.total_steps,
              stepMessage: status.step_message || "Synchronizing...",
            });
          }
        } else {
          result = status.last_result ?? null;
          break;
        }
      }

      if (!result) {
        setNotification("Sync is still running in the background. Check the sync status.");
        return;
      }
      if (result.success) {
        setNotification(
          result.message ||
            `Sync complete! ${result.holdings_count ?? 0} holdings, ${result.dividends_count ?? 0} received dividends synced from Trading 212.`
        );
        const now = new Date();
        setLastSyncedText(`Today, ${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`);
        await Promise.all([loadLiveData(), loadConnections()]);
      } else {
        const msg = result.error || result.message || "Sync notice";
        setNotification(`Sync notice: ${msg}`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Sync failed";
      setNotification(`Sync error: ${msg}`);
    } finally {
      setSyncProgress(null);
      setIsSyncing(false);
      setTimeout(() => setNotification(null), 8000);
    }
  };

  const activeHoldings: Holding[] = liveHoldings.map((h, i) => {
    const divYield = typeof h.dividend_yield === "number" && h.dividend_yield > 0 ? h.dividend_yield : 0;
    const annDiv =
      typeof h.annual_dividend === "number" && h.annual_dividend > 0
        ? h.annual_dividend
        : h.market_value * (divYield / 100);
    return {
      id: h.id || i + 1,
      ticker: h.ticker,
      name: h.name || h.ticker,
      shares: h.quantity,
      avgPrice: h.average_price,
      currentPrice: h.current_price,
      marketValue: h.market_value,
      unrealizedGain: h.unrealized_gain,
      unrealizedGainPercent: h.unrealized_gain_percent,
      dividendYield: divYield,
      annualDividend: annDiv,
      sector: h.sector || "Other",
      currency: h.currency || getDisplayCurrency(),
    };
  });

  const totalPortfolioValue =
    summary && summary.total_value > 0
      ? summary.total_value
      : activeHoldings.reduce((sum, h) => sum + h.marketValue, 0) + (summary?.free_cash || 0);

  const totalReceivedAllTime = useMemo(
    () => liveDividends.reduce((sum, d) => sum + d.amount, 0),
    [liveDividends]
  );

  const { receivedYtd, trailing12Months, monthlyAverage } = useMemo(() => {
    const now = new Date();
    const currentYear = now.getFullYear();
    const oneYearAgo = new Date(now);
    oneYearAgo.setFullYear(now.getFullYear() - 1);

    let ytd = 0;
    let ttm = 0;

    for (const d of liveDividends) {
      const dtStr = d.payment_date || d.ex_dividend_date;
      if (!dtStr) continue;
      const date = new Date(dtStr);
      if (isNaN(date.getTime())) continue;

      if (date.getFullYear() === currentYear) {
        ytd += d.amount;
      }
      if (date >= oneYearAgo && date <= now) {
        ttm += d.amount;
      }
    }

    const avg = ttm > 0 ? ttm / 12 : 0;
    return { receivedYtd: ytd, trailing12Months: ttm, monthlyAverage: avg };
  }, [liveDividends]);

  const forwardAnnualDividend = useMemo(() => {
    // 1. If holdings have annual_dividend (annual income of the whole
    //    position, as the analytics endpoints use it), sum across positions
    const fromHoldings = liveHoldings.reduce((sum, h) => {
      if (typeof h.annual_dividend === "number" && h.annual_dividend > 0) {
        return sum + h.annual_dividend;
      }
      if (typeof h.dividend_yield === "number" && h.dividend_yield > 0) {
        return sum + h.market_value * (h.dividend_yield / 100);
      }
      return sum;
    }, 0);

    if (fromHoldings > 0) return fromHoldings;

    // 2. Fallback to sum of expected dividends over next 12 months
    const now = new Date();
    const oneYearAhead = new Date(now);
    oneYearAhead.setFullYear(now.getFullYear() + 1);

    return liveExpected.reduce((sum, d) => {
      const dtStr = d.payment_date || d.ex_dividend_date;
      if (!dtStr) return sum;
      const date = new Date(dtStr);
      if (!isNaN(date.getTime()) && date >= now && date <= oneYearAhead) {
        return sum + d.amount;
      }
      return sum;
    }, 0);
  }, [liveHoldings, liveExpected]);

  const next30DaysDividends = useMemo(() => {
    const now = new Date();
    const thirtyDaysAhead = new Date(now.getTime() + 30 * 24 * 60 * 60 * 1000);

    return liveExpected.reduce((sum, d) => {
      const dtStr = d.payment_date || d.ex_dividend_date;
      if (!dtStr) return sum;
      const date = new Date(dtStr);
      if (!isNaN(date.getTime()) && date >= now && date <= thirtyDaysAhead) {
        return sum + d.amount;
      }
      return sum;
    }, 0);
  }, [liveExpected]);

  const sectorAllocations = useMemo(
    () => calculateSectorAllocations(activeHoldings, totalPortfolioValue),
    [activeHoldings, totalPortfolioValue]
  );

  const monthlyDividends = useMemo(
    () => calculateMonthlyDividends(liveDividends, liveExpected),
    [liveDividends, liveExpected]
  );

  if (isLocked && hasPassword) {
    return <LockScreen onUnlock={() => setIsLocked(false)} />;
  }

  return (
    <div className="min-h-screen flex flex-col">
      {/* Top Navigation */}
      <Navbar
        health={health}
        healthLoading={healthLoading}
        onRefreshHealth={checkHealth}
        onSync={handleSyncNow}
        isSyncing={isSyncing}
        lastSyncedText={lastSyncedText}
        connections={connections}
        onOpenConnections={() => setCurrentTab("connections")}
        updateInfo={updateInfo}
        hasPassword={hasPassword}
        onLock={() => setIsLocked(true)}
        syncProgress={syncProgress}
      />

      {/* New Version Available Banner */}
      {updateInfo?.update_available && (
        <div className="bg-amber-500/10 border-b border-amber-500/20 px-4 py-2 text-xs text-amber-900 transition-all duration-200">
          <div className="max-w-7xl mx-auto flex items-center justify-between gap-4">
            <div className="flex items-center gap-2">
              <span className="w-2 h-2 rounded-full bg-amber-500 animate-pulse" />
              <span>
                A new version of DivYield (<strong>{updateInfo.latest_version}</strong>) is available.
              </span>
            </div>
            <div className="flex items-center gap-3">
              <a
                href={updateInfo.download_url || updateInfo.release_url || "https://github.com/sunilsankar/DivYield/releases"}
                target="_blank"
                rel="noopener noreferrer"
                className="font-semibold underline hover:text-amber-700"
              >
                Download Update
              </a>
              <button
                onClick={() => setUpdateInfo(null)}
                className="text-amber-700 hover:text-amber-950 font-bold ml-1 cursor-pointer"
                title="Dismiss banner"
              >
                ✕
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Sync Progress Banner in Modern style */}
      {isSyncing && (
        <div className="bg-indigo-50 border-b border-indigo-100 px-4 py-3 text-slate-900 shadow-sm">
          <div className="max-w-xl mx-auto flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-xs font-semibold">
              <span className="flex items-center gap-2 truncate">
                <RefreshCw className="w-3.5 h-3.5 animate-spin text-indigo-600 shrink-0" />
                <span className="truncate text-slate-800">{syncProgress?.stepMessage || "Synchronizing portfolio & dividends..."}</span>
              </span>
              <span className="bg-white border border-indigo-200 text-indigo-700 px-2 py-0.5 rounded-full text-[11px] shrink-0 font-bold ml-2 shadow-xs">
                {syncProgress && syncProgress.totalSteps > 0
                  ? `Step ${syncProgress.currentStep}/${syncProgress.totalSteps} (${Math.round(
                      (syncProgress.currentStep / syncProgress.totalSteps) * 100
                    )}%)`
                  : "Syncing..."}
              </span>
            </div>
            <div className="w-full bg-indigo-100/70 rounded-full h-2.5 overflow-hidden p-0.5">
              <div
                className="bg-indigo-600 h-full rounded-full transition-all duration-300 ease-out"
                style={{
                  width: `${
                    syncProgress && syncProgress.totalSteps > 0
                      ? Math.max(8, Math.min(100, Math.round((syncProgress.currentStep / syncProgress.totalSteps) * 100)))
                      : 15
                  }%`,
                }}
              />
            </div>
          </div>
        </div>
      )}

      {/* Result Notification Banner (when not syncing) */}
      {!isSyncing && notification && (
        <div className="bg-emerald-50 border-b border-emerald-100 px-4 py-2.5 text-center text-xs font-medium text-emerald-900 flex items-center justify-center gap-2">
          <Sparkles className="w-4 h-4 text-emerald-600" />
          <span>{notification}</span>
        </div>
      )}

      {/* Main Container */}
      <div className="max-w-7xl mx-auto w-full px-4 md:px-6 py-6 flex-1 flex flex-col md:flex-row gap-6">
        {/* Left Sidebar */}
        <Sidebar currentTab={currentTab} onTabChange={setCurrentTab} />

        {/* Right Main Content Area */}
        <main className="flex-1 flex flex-col gap-6 min-w-0">
          <div key={currentTab} className="animate-fade-in flex-1 flex flex-col gap-6">
            {currentTab === "dashboard" && (
            <>
              {/* System Connectivity Banner */}
              <SystemStatusBanner
                health={health}
                loading={healthLoading}
                onRefresh={() => Promise.all([checkHealth(), loadConnections()]).then(() => undefined)}
              />

              {/* Statistics Panels */}
              <StatCards
                portfolioValue={totalPortfolioValue}
                dailyChange={summary?.unrealized_pnl ?? 0}
                dailyChangePercent={summary?.unrealized_pnl_percent ?? 0}
                totalReceivedAllTime={totalReceivedAllTime}
                receivedYtd={receivedYtd}
                trailing12Months={trailing12Months}
                monthlyAverage={monthlyAverage}
                forwardDividend={forwardAnnualDividend}
                next30Days={next30DaysDividends}
              />

              {activeHoldings.length === 0 && (
                <div className="bg-white rounded-2xl border border-slate-200/80 shadow-sm p-8 text-center flex flex-col items-center justify-center gap-4">
                  <div className="w-12 h-12 rounded-xl bg-indigo-50 border border-indigo-200/60 flex items-center justify-center text-indigo-600">
                    <Wallet className="w-6 h-6" />
                  </div>
                  <div>
                    <h3 className="text-lg font-bold text-slate-900 tracking-tight">Portfolio Ready for Sync</h3>
                    <p className="text-xs text-slate-500 max-w-md mx-auto mt-1">
                      Configure your Trading 212 API credentials in Connections and click <strong>Sync Now</strong> to fetch your real holdings, orders, and dividend history.
                    </p>
                  </div>
                  <div className="flex flex-wrap items-center justify-center gap-3 mt-1">
                    <button
                      onClick={() => setCurrentTab("connections")}
                      className="bg-white hover:bg-slate-50 border border-slate-200 text-slate-700 px-4 py-2 text-xs font-semibold rounded-xl shadow-sm transition-all"
                    >
                      Configure API Keys &rarr;
                    </button>
                    <button
                      onClick={handleSyncNow}
                      disabled={isSyncing}
                      className="bg-indigo-600 hover:bg-indigo-700 text-white px-4 py-2 text-xs font-semibold rounded-xl shadow-sm flex items-center gap-2 transition-all disabled:opacity-50"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${isSyncing ? "animate-spin" : ""}`} />
                      {isSyncing ? "Syncing..." : "Sync Now"}
                    </button>
                  </div>
                </div>
              )}

              {/* Graphical Charts Section: Allocation Donut + Monthly Dividend Stream */}
              <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
                <div className="lg:col-span-5">
                  <AllocationChart
                    data={sectorAllocations}
                    totalValue={totalPortfolioValue}
                  />
                </div>
                <div className="lg:col-span-7">
                  <DividendBarChart data={monthlyDividends} />
                </div>
              </div>

              {/* Secondary Widgets Section: Top Yielding Holdings */}
              <div className="grid grid-cols-1 gap-6">
                <TopHoldings
                  holdings={activeHoldings}
                  onViewAllHoldings={() => setCurrentTab("holdings")}
                />
              </div>
            </>
          )}

          {currentTab === "holdings" && (
            <HoldingsView
              holdings={activeHoldings}
              closedPositions={closedPositions}
              onTriggerSync={handleSyncNow}
              isSyncing={isSyncing}
            />
          )}

          {currentTab === "transactions" && (
            <TransactionsView
              onOpenConnections={() => setCurrentTab("connections")}
              onTriggerSync={handleSyncNow}
              isSyncing={isSyncing}
            />
          )}

          {currentTab === "dividends" && (
            <DividendsView
              receivedDividends={liveDividends}
              expectedDividends={liveExpected}
              monthlyChartData={monthlyDividends}
              totalAnnualExpected={forwardAnnualDividend > 0 ? forwardAnnualDividend : trailing12Months}
              onOpenCalendar={() => setCurrentTab("calendar")}
              onTriggerSync={handleSyncNow}
              isSyncing={isSyncing}
            />
          )}

          {currentTab === "calendar" && (
            <DividendCalendarView
              receivedDividends={liveDividends}
              expectedDividends={liveExpected}
              holdings={activeHoldings}
              currency={summary?.currency || getDisplayCurrency()}
            />
          )}

          {currentTab === "analytics" && (
            <AnalyticsView />
          )}

          {currentTab === "planner" && (
            <IncomePlannerView
              onNavigateToHoldings={() => setCurrentTab("holdings")}
              onNavigateToCalendar={() => setCurrentTab("calendar")}
            />
          )}

          {currentTab === "diversification" && (
            <DiversificationView
              onNavigateToHoldings={() => setCurrentTab("holdings")}
              onNavigateToSync={() => setCurrentTab("connections")}
            />
          )}

          {currentTab === "reports" && (
            <ReportsView appVersion={health?.version} />
          )}

          {currentTab === "tax" && (
            <TaxEstimatorView />
          )}

          {currentTab === "data-tools" && (
            <DataToolsView />
          )}

          {currentTab === "connections" && (
            <ConnectionsManager onConnectionChange={loadConnections} />
          )}

          {currentTab === "settings" && (
            <div className="bg-white rounded-2xl border border-slate-200/80 shadow-sm p-6 space-y-6">
              <div className="pb-4 border-b border-slate-100 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                <div>
                  <h2 className="text-xl font-bold text-slate-900 tracking-tight">
                    System Preferences & Config
                  </h2>
                  <p className="text-xs text-slate-500 mt-0.5">
                    DivYield configuration stored locally in SQLite (WAL mode)
                  </p>
                </div>
                <button
                  onClick={() => setCurrentTab("connections")}
                  className="px-4 py-2 text-xs font-semibold bg-indigo-600 hover:bg-indigo-700 text-white rounded-xl shadow-sm flex items-center gap-2 self-start transition-all"
                >
                  <KeyRound className="w-4 h-4" />
                  Manage API Connections
                </button>
              </div>

              <div className="space-y-4 max-w-md text-xs">
                <div>
                  <label className="block font-semibold text-slate-700 mb-1.5">Base Currency</label>
                  <select
                    value={baseCurrency}
                    onChange={(e) => handleBaseCurrencyChange(e.target.value)}
                    className="w-full p-2 bg-slate-50 border border-slate-200 rounded-xl text-xs font-medium text-slate-700 focus:outline-none focus:ring-2 focus:ring-indigo-500"
                  >
                    <option value="EUR">EUR (€) — Euro (Default)</option>
                    <option value="USD">USD ($) — US Dollar</option>
                    <option value="GBP">GBP (£) — British Pound</option>
                  </select>
                  <p className="text-[11px] text-slate-500 mt-1">
                    {accountCurrencySource === "trading212"
                      ? "Values use the account currency Trading 212 reports."
                      : "Used as the account currency until Trading 212 reports one. Saved automatically."}
                  </p>
                </div>
                <div>
                  <label className="block font-semibold text-slate-700 mb-1.5">Tax Jurisdiction</label>
                  <select className="w-full p-2 bg-slate-50 border border-slate-200 rounded-xl text-xs font-medium text-slate-700 focus:outline-none focus:ring-2 focus:ring-indigo-500">
                    <option value="NL">Netherlands (Box 3 - Wealth Tax)</option>
                  </select>
                </div>
                <div>
                  <label className="block font-semibold text-slate-700 mb-1.5">Sync Frequency</label>
                  <select
                    value={syncFrequency}
                    onChange={(e) => handleSyncFrequencyChange(e.target.value)}
                    className="w-full p-2 bg-slate-50 border border-slate-200 rounded-xl text-xs font-medium text-slate-700 focus:outline-none focus:ring-2 focus:ring-indigo-500"
                  >
                    <option value="manual">Manual ("Sync Now" button only)</option>
                    <option value="daily">Daily Auto-Sync (Background)</option>
                  </select>
                  {syncFrequency === "daily" && (
                    <p className="text-[11px] text-slate-500 mt-1">
                      Runs daily in the background. If you click "Sync Now" while auto-sync is running, it safely attaches without conflicting.
                    </p>
                  )}
                </div>
              </div>

              {/* Application Lock & Password Protection */}
              <div className="p-4 bg-white border border-slate-200/80 rounded-xl text-xs space-y-4 shadow-2xs">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-2">
                    <Lock className="w-4 h-4 text-primary" />
                    <div>
                      <span className="font-bold text-slate-900 text-xs block">
                        Application Lock & Password Protection
                      </span>
                      <span className="text-[11px] text-slate-500">
                        Protect your portfolio on launch with an encrypted local password
                      </span>
                    </div>
                  </div>
                  {hasPassword ? (
                    <span className="px-2 py-0.5 rounded-full bg-emerald-100 text-emerald-800 text-[10px] font-semibold flex items-center gap-1">
                      <ShieldCheck className="w-3 h-3" /> Enabled
                    </span>
                  ) : (
                    <span className="px-2 py-0.5 rounded-full bg-slate-100 text-slate-600 text-[10px] font-semibold">
                      Disabled
                    </span>
                  )}
                </div>

                {passwordStatusMsg && (
                  <div
                    className={`p-2.5 rounded-lg text-xs font-medium ${
                      passwordStatusMsg.error
                        ? "bg-rose-50 text-rose-700 border border-rose-200"
                        : "bg-emerald-50 text-emerald-700 border border-emerald-200"
                    }`}
                  >
                    {passwordStatusMsg.text}
                  </div>
                )}

                {hasPassword ? (
                  <div className="space-y-3 pt-1 border-t border-slate-100">
                    <div className="flex items-center gap-3">
                      <button
                        type="button"
                        onClick={() => setIsLocked(true)}
                        className="px-3 py-1.5 bg-slate-800 hover:bg-slate-900 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                      >
                        <Lock className="w-3.5 h-3.5" />
                        Lock App Now
                      </button>
                    </div>

                    <form onSubmit={handleRemovePassword} className="pt-2 flex flex-col sm:flex-row gap-2 items-start sm:items-center">
                      <input
                        type="password"
                        placeholder="Current password to remove lock"
                        value={currentPasswordInput}
                        onChange={(e) => setCurrentPasswordInput(e.target.value)}
                        className="p-2 bg-slate-50 border border-slate-200 rounded-lg text-xs font-medium text-slate-800 focus:outline-none focus:ring-2 focus:ring-primary w-full sm:w-64"
                      />
                      <button
                        type="submit"
                        disabled={isSettingPassword || !currentPasswordInput}
                        className="px-3 py-2 bg-rose-600 hover:bg-rose-700 disabled:opacity-50 text-white rounded-lg text-xs font-semibold transition-colors cursor-pointer"
                      >
                        Remove Password
                      </button>
                    </form>
                  </div>
                ) : (
                  <form onSubmit={handleSetPassword} className="space-y-3 pt-1 border-t border-slate-100">
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                      <div>
                        <label className="block text-[11px] font-semibold text-slate-700 mb-1">
                          New App Password
                        </label>
                        <input
                          type="password"
                          placeholder="Enter password"
                          value={newPasswordInput}
                          onChange={(e) => setNewPasswordInput(e.target.value)}
                          className="w-full p-2 bg-slate-50 border border-slate-200 rounded-lg text-xs font-medium text-slate-800 focus:outline-none focus:ring-2 focus:ring-primary"
                        />
                      </div>
                      <div>
                        <label className="block text-[11px] font-semibold text-slate-700 mb-1">
                          Confirm Password
                        </label>
                        <input
                          type="password"
                          placeholder="Re-enter password"
                          value={confirmPasswordInput}
                          onChange={(e) => setConfirmPasswordInput(e.target.value)}
                          className="w-full p-2 bg-slate-50 border border-slate-200 rounded-lg text-xs font-medium text-slate-800 focus:outline-none focus:ring-2 focus:ring-primary"
                        />
                      </div>
                    </div>
                    <button
                      type="submit"
                      disabled={isSettingPassword || !newPasswordInput}
                      className="px-3.5 py-2 bg-primary hover:bg-primary-hover disabled:opacity-50 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                    >
                      <Lock className="w-3.5 h-3.5" />
                      Enable Password Lock
                    </button>
                  </form>
                )}
              </div>

              {/* Security Audit Badge in Settings */}
              <div className="p-4 bg-slate-50 border border-slate-200/80 rounded-xl text-xs space-y-1.5">
                <span className="font-bold text-slate-900 block text-xs">Security & Privacy Checklist</span>
                <p className="text-slate-600">✓ Encrypted credential storage enabled (Fernet AES-256 file)</p>
                <p className="text-slate-600">✓ Trading 212 order execution strictly forbidden and disabled</p>
                <p className="text-slate-600">✓ Zero secrets written to SQLite or browser storage</p>
              </div>

              {/* Application & Installation Info */}
              <div className="p-4 bg-slate-50 border border-slate-200/80 rounded-xl text-xs space-y-2">
                <div className="flex items-center justify-between">
                  <span className="font-bold text-slate-900 text-xs">Application & System Integration</span>
                  <div className="flex items-center gap-2">
                    <span className="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-indigo-100 text-indigo-700">
                      {health?.version ? `v${health.version}` : "v1.0.1"}
                    </span>
                    <button
                      onClick={handleCheckUpdate}
                      disabled={isCheckingUpdate}
                      className="px-2 py-0.5 rounded bg-indigo-600 hover:bg-indigo-700 disabled:opacity-50 text-white font-medium text-[11px] transition-colors cursor-pointer"
                    >
                      {isCheckingUpdate ? "Checking..." : "Check Updates"}
                    </button>
                  </div>
                </div>
                {updateInfo?.update_available && (
                  <div className="p-2.5 bg-emerald-50 border border-emerald-200/80 rounded-lg flex items-center justify-between gap-2 text-[11px] text-emerald-900">
                    <span>
                      Update available: <strong>{updateInfo.latest_version}</strong>
                    </span>
                    <a
                      href={updateInfo.download_url || updateInfo.release_url || "https://github.com/sunilsankar/DivYield/releases"}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="px-2.5 py-1 rounded bg-emerald-600 hover:bg-emerald-700 text-white font-semibold text-[11px] transition-colors"
                    >
                      Download Update
                    </a>
                  </div>
                )}
                <div className="flex items-center justify-between text-[11px] text-slate-600 pt-0.5 border-b border-slate-200/60 pb-2">
                  <span>Author: <strong className="text-slate-800 font-semibold">Sunil Sankar</strong></span>
                  <a
                    href="https://github.com/sunilsankar/DivYield"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1.5 px-2 py-1 rounded-md bg-white border border-slate-200/80 hover:bg-slate-100 text-slate-800 font-semibold text-[11px] transition-colors"
                  >
                    <svg className="w-3.5 h-3.5 fill-current" viewBox="0 0 24 24" aria-hidden="true">
                      <path fillRule="evenodd" clipRule="evenodd" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z" />
                    </svg>
                    <span>GitHub</span>
                  </a>
                </div>
                <div className="p-2.5 bg-amber-50/70 border border-amber-200/60 rounded-lg flex items-start gap-2 text-[11px] text-amber-900 leading-relaxed">
                  <span className="font-semibold text-amber-800 shrink-0">Disclaimer:</span>
                  <span>
                    This app is for forecasting purposes only. Dividend projections and financial estimates can differ from official Trading 212 data, so independent investigation is required.
                  </span>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
                  <div className="p-3 bg-white rounded-lg border border-slate-200/60 flex flex-col gap-1">
                    <span className="font-semibold text-slate-800">Shortcuts & Launchers</span>
                    <p className="text-slate-500 text-[11px] leading-relaxed">
                      Desktop and Start Menu shortcuts are installed with the official DivYield icon.
                    </p>
                  </div>
                  <div className="p-3 bg-white rounded-lg border border-slate-200/60 flex flex-col gap-1">
                    <span className="font-semibold text-slate-800">Uninstall Options</span>
                    <p className="text-slate-500 text-[11px] leading-relaxed">
                      Windows: <strong>Start Menu → DivYield → Uninstall DivYield</strong> or via <strong>Windows Settings → Installed Apps</strong>. macOS: Move DivYield from Applications to Trash.
                    </p>
                  </div>
                </div>
              </div>

              {/* Application Logs & Network Diagnostics */}
              <div className="p-4 bg-slate-50 border border-slate-200/80 rounded-xl text-xs space-y-2.5">
                <div className="flex items-center justify-between gap-3">
                  <div className="flex items-center gap-2">
                    <FileText className="w-4 h-4 text-indigo-600" />
                    <span className="font-bold text-slate-900 text-xs">Application Logs & Network Diagnostics</span>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={diagnosticsEnabled}
                    aria-label="Toggle Application Logs & Network Diagnostics"
                    disabled={diagnosticsLoading}
                    onClick={handleToggleDiagnostics}
                    className={`flex items-center gap-2 px-2.5 py-1 rounded-full text-[11px] font-semibold transition-all duration-150 cursor-pointer disabled:opacity-60 ${
                      diagnosticsEnabled
                        ? "bg-indigo-600 text-white"
                        : "bg-slate-200 hover:bg-slate-300 text-slate-700"
                    }`}
                  >
                    <span
                      className={`relative inline-flex h-4 w-7 items-center rounded-full transition-colors ${
                        diagnosticsEnabled ? "bg-white/30" : "bg-slate-400"
                      }`}
                    >
                      <span
                        className={`inline-block h-3 w-3 transform rounded-full bg-white transition-transform ${
                          diagnosticsEnabled ? "translate-x-3.5" : "translate-x-0.5"
                        }`}
                      />
                    </span>
                    <span>{diagnosticsEnabled ? "Enabled" : "Disabled"}</span>
                  </button>
                </div>
                <p className="text-slate-600 text-[11px] leading-relaxed">
                  {diagnosticsEnabled
                    ? "DivYield logs all outbound Trading 212 and Yahoo Finance API connections, response codes, and network/firewall events to help diagnose connection problems."
                    : "Diagnostic file logging is off. Enable the toggle switch to create the rotating log file and record network events."}
                </p>
                {diagnosticsEnabled && (
                  <div className="flex items-center gap-2 pt-1">
                    <div className="flex-1 bg-white border border-slate-200/80 rounded-lg px-3 py-2 font-mono text-[11px] text-slate-700 truncate select-all">
                      {diagnosticsLogPath || health?.log_path || "divyield.log"}
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        const logPath = diagnosticsLogPath || health?.log_path;
                        if (logPath) {
                          navigator.clipboard.writeText(logPath);
                          setCopiedLogPath(true);
                          setTimeout(() => setCopiedLogPath(false), 2000);
                        }
                      }}
                      className="px-3 py-2 bg-white hover:bg-slate-100 border border-slate-200/80 text-slate-700 rounded-lg font-medium text-xs flex items-center gap-1.5 transition-colors shrink-0 cursor-pointer"
                      title="Copy Log File Path"
                    >
                      {copiedLogPath ? (
                        <>
                          <Check className="w-3.5 h-3.5 text-emerald-600" />
                          <span className="text-emerald-700 font-semibold">Copied!</span>
                        </>
                      ) : (
                        <>
                          <Copy className="w-3.5 h-3.5 text-slate-500" />
                          <span>Copy Path</span>
                        </>
                      )}
                    </button>
                  </div>
                )}
                {diagnosticsEnabled && (diagnosticsLogExists || health?.log_exists) && (
                  <p className="text-[11px] text-emerald-700 font-medium">
                    Log file ready at path above.
                  </p>
                )}
              </div>

              {/* Danger Zone: Reset Database & API Key */}
              <div className="p-5 bg-rose-50/50 border border-rose-200/80 rounded-2xl text-xs space-y-4">
                <div className="flex items-center gap-2 text-rose-900 font-bold text-sm">
                  <AlertTriangle className="w-4 h-4 text-rose-600" />
                  <span>Danger Zone: Clear Database & Reload</span>
                </div>
                <p className="text-slate-600 text-xs leading-relaxed">
                  Clear all local holdings, transaction history, and dividend data from your SQLite database. Use this if you want to perform a clean re-sync from Trading 212 or completely reset the app.
                </p>
                <div className="flex flex-wrap items-center gap-3 pt-1">
                  <button
                    type="button"
                    onClick={() => {
                      setResetWipeCredentials(false);
                      setResetModalOpen(true);
                    }}
                    className="px-3.5 py-2 text-xs font-semibold bg-white hover:bg-slate-50 border border-slate-300 text-slate-700 rounded-xl shadow-xs transition-all flex items-center gap-1.5 cursor-pointer"
                  >
                    <RefreshCw className="w-3.5 h-3.5 text-slate-500" />
                    Clear Database Only (Keep API Key)
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setResetWipeCredentials(true);
                      setResetModalOpen(true);
                    }}
                    className="px-3.5 py-2 text-xs font-semibold bg-rose-600 hover:bg-rose-700 text-white rounded-xl shadow-xs transition-all flex items-center gap-1.5 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Factory Reset (Clear DB & API Key)
                  </button>
                </div>
              </div>
            </div>
          )}
          </div>
        </main>
      </div>

      {/* Factory Reset Confirmation Modal */}
      {resetModalOpen && (
        <div 
          className="fixed inset-0 z-50 bg-slate-900/60 backdrop-blur-xs flex items-center justify-center p-4 animate-fade-in-up"
          onClick={() => setResetModalOpen(false)}
        >
          <div 
            className="bg-white rounded-2xl max-w-md w-full p-6 shadow-2xl border border-slate-200 space-y-4 overscroll-contain max-h-[90vh] overflow-y-auto custom-scrollbar"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center gap-3 text-rose-600">
              <div className="w-10 h-10 rounded-xl bg-rose-50 border border-rose-200/80 flex items-center justify-center">
                <AlertTriangle className="w-5 h-5 text-rose-600" />
              </div>
              <div>
                <h3 className="text-base font-bold text-slate-900">
                  {resetWipeCredentials ? "Confirm Factory Reset" : "Confirm Database Reset"}
                </h3>
                <p className="text-xs text-slate-500">This action cannot be undone</p>
              </div>
            </div>

            <p className="text-xs text-slate-600 leading-relaxed">
              {resetWipeCredentials
                ? "This will permanently delete all synced holdings, transactions, and dividend records from your local database, AND remove your saved Trading 212 API key from encrypted storage. DivYield will revert to its initial clean state."
                : "This will permanently delete all synced holdings, transactions, and dividend records from your local database. Your saved API key will remain intact so you can immediately re-sync fresh data."}
            </p>

            <div className="flex items-center justify-end gap-3 pt-2">
              <button
                type="button"
                onClick={() => setResetModalOpen(false)}
                disabled={isResetting}
                className="px-4 py-2 text-xs font-semibold bg-slate-100 hover:bg-slate-200 text-slate-700 rounded-xl transition-all cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={handleFactoryReset}
                disabled={isResetting}
                className="px-4 py-2 text-xs font-semibold bg-rose-600 hover:bg-rose-700 text-white rounded-xl shadow-xs transition-all flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
              >
                {isResetting ? <RefreshCw className="w-3.5 h-3.5 animate-spin" /> : <Trash2 className="w-3.5 h-3.5" />}
                {isResetting ? "Resetting..." : "Yes, Reset Everything"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Footer */}
      <footer className="border-t border-slate-200/80 bg-white/70 py-4 px-6 mt-8">
        <div className="max-w-7xl mx-auto flex flex-col sm:flex-row items-center justify-between gap-2 text-xs text-slate-500">
          <div className="flex items-center gap-2">
            <span className="font-bold text-slate-900 text-sm">DivYield</span>
            <span>•</span>
            <span>Local-first portfolio & dividend tracker</span>
          </div>
          <div>
            Axum `/api/v1` • SQLite (WAL) • Strict Read-Only Trading 212
          </div>
        </div>
      </footer>
    </div>
  );
}

export default App;
