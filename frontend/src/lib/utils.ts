import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

// Currency used when a caller doesn't pass one: the account currency, set by
// App from the portfolio summary. Defaults to EUR until that loads.
let displayCurrency = "EUR";

export function setDisplayCurrency(currency?: string | null): void {
  if (currency && /^[A-Za-z]{3}$/.test(currency)) displayCurrency = currency.toUpperCase();
}

export function getDisplayCurrency(): string {
  return displayCurrency;
}

export function currencySymbol(currency: string = displayCurrency): string {
  const part = new Intl.NumberFormat("en-IE", { style: "currency", currency })
    .formatToParts(0)
    .find((p) => p.type === "currency");
  return part?.value ?? currency;
}

export function formatCurrency(amount: number, currency: string = displayCurrency): string {
  return new Intl.NumberFormat("en-IE", {
    style: "currency",
    currency: currency,
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(amount);
}

export function formatPercent(value: number): string {
  return `${value >= 0 ? "+" : ""}${value.toFixed(2)}%`;
}

// Trading 212 ticker (ASML_NL_EQ) to its public instrument page.
export function getTrading212InstrumentUrl(ticker: string): string {
  const base = "https://www.trading212.com/trading-instruments/invest";
  if (!ticker) return base;
  const clean = ticker.trim().toUpperCase();
  const match = clean.match(/^([A-Z0-9.\-]+)_([A-Z]{2})(?:_EQ)?$/);
  if (match) {
    const country = match[2] === "UK" ? "GB" : match[2];
    return `${base}/${match[1]}.${country}`;
  }
  return `${base}/${clean.replace(/_EQ$/, "")}.US`;
}
