import React, { useEffect, useState } from "react";
import { Check, Database, RefreshCw, Server, ShieldCheck } from "lucide-react";
import { HealthStatus } from "@/types";
import { getDisplayCurrency } from "@/lib/utils";

interface SystemStatusBannerProps {
  health: HealthStatus | null;
  loading: boolean;
  onRefresh: () => Promise<void> | void;
}

export const SystemStatusBanner: React.FC<SystemStatusBannerProps> = ({
  health,
  loading,
  onRefresh,
}) => {
  const [justChecked, setJustChecked] = useState(false);

  useEffect(() => {
    if (!justChecked) return;
    const timer = window.setTimeout(() => setJustChecked(false), 2000);
    return () => window.clearTimeout(timer);
  }, [justChecked]);

  const handleCheck = async () => {
    await onRefresh();
    setJustChecked(true);
  };

  const checkedTime = health?.timestamp
    ? new Date(health.timestamp).toLocaleTimeString([], {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
      })
    : null;

  return (
    <div className="bg-slate-50/80 rounded-2xl border border-slate-200/80 p-4 transition-all duration-200">
      <div className="flex flex-col md:flex-row items-start md:items-center justify-between gap-4">
        {/* Left: Backend & SQLite Status */}
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-white border border-slate-200 flex items-center justify-center shadow-xs flex-shrink-0 text-slate-700">
            <Server className="w-5 h-5 text-indigo-600" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h3 className="font-semibold text-sm text-slate-900">
                System Status: {health?.app || "DivYield Core"}
              </h3>
              <span
                className={`px-2 py-0.5 text-[10px] font-semibold rounded-full ${
                  health?.status === "ok"
                    ? "bg-emerald-100 text-emerald-800"
                    : "bg-rose-100 text-rose-800"
                }`}
              >
                {loading
                  ? "PINGING..."
                  : health?.status === "ok"
                  ? "OPERATIONAL"
                  : "DISCONNECTED"}
              </span>
            </div>
            <p className="text-xs text-slate-500 mt-0.5">
              SQLite (WAL Mode) • Local-first API
              {typeof health?.latencyMs === "number" ? ` (${health.latencyMs}ms)` : ""} • Currency:{" "}
              {getDisplayCurrency()}
              {checkedTime ? ` • Checked ${checkedTime}` : ""}
            </p>
          </div>
        </div>

        {/* Center / Security Items */}
        <div className="flex flex-wrap items-center gap-2.5 text-xs">
          <div className="flex items-center gap-1.5 px-3 py-1.5 bg-white border border-slate-200 rounded-xl text-slate-700">
            <Database className="w-3.5 h-3.5 text-slate-500" />
            <span className="font-medium">
              DB: {health?.database || "initializing"}
            </span>
          </div>

          <div className="flex items-center gap-1.5 px-3 py-1.5 bg-emerald-50 border border-emerald-200 rounded-xl text-emerald-800">
            <ShieldCheck className="w-3.5 h-3.5 text-emerald-600" />
            <span className="font-semibold">
              Trading 212: Read-Only
            </span>
          </div>

          <button
            type="button"
            onClick={handleCheck}
            disabled={loading}
            className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-white border border-slate-200 hover:bg-slate-100 text-xs font-medium text-indigo-600 hover:text-indigo-800 ml-1 transition-colors cursor-pointer disabled:opacity-60"
          >
            {justChecked && !loading ? (
              <>
                <Check className="w-3.5 h-3.5 text-emerald-600" />
                <span className="text-emerald-700">Checked</span>
              </>
            ) : (
              <>
                <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
                <span>{loading ? "Checking..." : "Check status"}</span>
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
};
