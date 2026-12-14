import * as SQLite from 'expo-sqlite';
import {
  ClosedPosition,
  DividendEvent,
  Holding,
  IncomePlannerData,
  MissingDaySuggestion,
  PlannerHoldingRecommendation,
  PlannerMonth,
  PortfolioSummary,
  Transaction,
} from '../types';
import { apiGet, apiPost } from './api';
import {
  getMissingDaySuggestions,
  getDaysInMonth,
  ValidatedFutureInvestment,
} from './futureInvestments';

/**
 * The portfolio data lives in the Rust core (SQLite); this module reads it
 * over the local API. The local SQLite file only keeps app-local settings
 * (theme, notifications, discovery cache).
 */

let dbInstance: SQLite.SQLiteDatabase | null = null;
let dbInitPromise: Promise<SQLite.SQLiteDatabase> | null = null;

export async function getDb(): Promise<SQLite.SQLiteDatabase> {
  if (dbInstance) {
    return dbInstance;
  }
  if (!dbInitPromise) {
    dbInitPromise = (async () => {
      try {
        const db = await SQLite.openDatabaseAsync('divyield.db');
        await initDatabase(db);
        dbInstance = db;
        return db;
      } catch (err) {
        dbInitPromise = null;
        throw err;
      }
    })();
  }
  return dbInitPromise;
}

export async function initDatabase(db: SQLite.SQLiteDatabase): Promise<void> {
  await db.execAsync(`
    PRAGMA journal_mode = WAL;

    CREATE TABLE IF NOT EXISTS settings (
      key TEXT PRIMARY KEY,
      value TEXT,
      updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
    );
  `);
}

export async function getSetting(key: string, defaultValue: string = ''): Promise<string> {
  const db = await getDb();
  const row = await db.getFirstAsync<{ value: string }>('SELECT value FROM settings WHERE key = ?', key);
  return row ? row.value : defaultValue;
}

export async function setSetting(key: string, value: string): Promise<void> {
  const db = await getDb();
  await db.runAsync(
    `INSERT INTO settings (key, value, updated_at) VALUES (?, ?, CURRENT_TIMESTAMP)
     ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP`,
    key,
    value
  );
}

export const saveSetting = setSetting;

interface ApiPortfolioSummary {
  total_value: number;
  holdings_value: number;
  total_invested: number;
  unrealized_pnl: number;
  unrealized_pnl_percent: number;
  free_cash: number;
  total_cash: number;
  currency: string;
  holdings_count: number;
  last_synced: string | null;
}

export async function getPortfolioSummary(): Promise<PortfolioSummary> {
  const p = await apiGet<ApiPortfolioSummary>('/portfolio');
  return {
    total_value: p.total_value,
    holdings_value: p.holdings_value,
    total_invested: p.total_invested,
    unrealized_pnl: p.unrealized_pnl,
    pnl_percent: p.unrealized_pnl_percent,
    free_cash: p.free_cash,
    total_cash: p.total_cash,
    holdings_count: p.holdings_count,
    account_currency: p.currency || 'EUR',
    last_synced: p.last_synced ?? undefined,
  };
}

interface ApiHolding {
  id: number;
  provider: string;
  external_id: string | null;
  ticker: string;
  name: string;
  isin: string | null;
  currency: string;
  quantity: number;
  average_price: number;
  current_price: number;
  market_value: number;
  unrealized_gain: number;
  unrealized_gain_percent: number;
  updated_at: string | null;
  sector: string | null;
  industry: string | null;
  dividend_yield: number | null;
  annual_dividend: number | null;
  payout_frequency: string | null;
}

interface ApiHoldingsResponse {
  holdings: ApiHolding[];
  count: number;
  total_market_value: number;
  currency: string;
}

function toHolding(h: ApiHolding): Holding {
  // The core stores the position in the account currency; the exchange rate
  // follows from the market value and the price.
  const fxRate =
    h.quantity > 0 && h.current_price > 0 ? h.market_value / (h.quantity * h.current_price) : 1;
  return {
    id: h.id,
    ticker: h.ticker,
    name: h.name,
    isin: h.isin,
    quantity: h.quantity,
    average_price: h.average_price,
    current_price: h.current_price,
    market_value: h.market_value,
    currency: h.currency,
    fx_rate: fxRate,
    ppl: h.unrealized_gain,
    sector: h.sector,
    industry: h.industry,
    dividend_yield: h.dividend_yield ?? undefined,
    annual_dividend: h.annual_dividend ?? undefined,
    payout_frequency: h.payout_frequency,
    provider: h.provider,
    external_id: h.external_id,
    updated_at: h.updated_at ?? undefined,
  };
}

export async function getHoldings(): Promise<Holding[]> {
  const res = await apiGet<ApiHoldingsResponse>('/holdings');
  return res.holdings.map(toHolding);
}

interface ApiTransaction {
  id: number;
  date: string;
  ticker: string;
  type: string;
  quantity: number;
  price: number;
  amount: number;
  fees: number;
  currency: string;
  external_id: string | null;
  source: string;
  notes: string | null;
  synced_at: string | null;
}

interface ApiTransactionsResponse {
  transactions: ApiTransaction[];
  total_count: number;
  limit: number;
  offset: number;
}

/** The core can report provider specific types (LENDING_INTEREST, ...). */
const TRANSACTION_TYPES = ['BUY', 'SELL', 'DIVIDEND', 'CASH', 'INTEREST'];

function toTransactionType(type: string): Transaction['type'] {
  const upper = type.toUpperCase();
  return (TRANSACTION_TYPES.includes(upper) ? upper : 'CASH') as Transaction['type'];
}

export async function getTransactions(limit: number = 100): Promise<Transaction[]> {
  const all: ApiTransaction[] = [];
  const pageSize = 200;
  let offset = 0;
  while (all.length < limit) {
    const res = await apiGet<ApiTransactionsResponse>(
      `/transactions?limit=${pageSize}&offset=${offset}`
    );
    all.push(...res.transactions);
    offset += res.transactions.length;
    if (res.transactions.length < pageSize || offset >= res.total_count) {
      break;
    }
  }
  return all.slice(0, limit).map((t) => ({
    id: t.id,
    type: toTransactionType(t.type),
    ticker: t.ticker,
    quantity: t.quantity,
    price: t.price,
    total_amount: t.amount,
    currency: t.currency,
    date: t.date,
    provider: t.source,
    external_id: t.external_id,
    notes: t.notes,
  }));
}

/// Positions that were opened and closed again: derived from the
/// BUY/SELL transaction history by the core.
export async function getClosedPositions(): Promise<ClosedPosition[]> {
  const res = await apiGet<{ positions: ClosedPosition[]; count: number }>('/holdings/closed');
  return res.positions;
}

export async function getStats(): Promise<{ holdings: number; dividends: number; transactions: number }> {
  const [holdings, dividends, transactions] = await Promise.all([
    apiGet<ApiHoldingsResponse>('/holdings'),
    apiGet<ApiDividendsResponse>('/dividends'),
    apiGet<ApiTransactionsResponse>('/transactions?limit=1'),
  ]);
  return {
    holdings: holdings.count,
    dividends: dividends.count,
    transactions: transactions.total_count,
  };
}

interface ApiDividend {
  id: number;
  ticker: string;
  company_name: string | null;
  declaration_date: string | null;
  ex_dividend_date: string | null;
  record_date: string | null;
  payment_date: string | null;
  amount: number;
  currency: string;
  source: string;
  status: string;
  external_id: string | null;
  updated_at: string | null;
}

interface ApiDividendsResponse {
  dividends: ApiDividend[];
  total_amount: number;
  currency: string;
  count: number;
}

function toDividend(d: ApiDividend): DividendEvent {
  return {
    id: d.id,
    ticker: d.ticker,
    company_name: d.company_name,
    amount: d.amount,
    currency: d.currency,
    payment_date: d.payment_date ?? '',
    ex_dividend_date: d.ex_dividend_date,
    status: d.status as DividendEvent['status'],
    source: d.source,
    external_id: d.external_id,
    created_at: d.updated_at ?? undefined,
  };
}

export async function getDividends(): Promise<DividendEvent[]> {
  const res = await apiGet<ApiDividendsResponse>('/dividends');
  return res.dividends.map(toDividend);
}

export async function exportAllDataAsCsv(): Promise<string> {
  const holdings = await getHoldings();
  const divs = await getDividends();
  const txs = await getTransactions(2000);

  const escapeCsv = (val: any) => {
    if (val === null || val === undefined) return '';
    const str = String(val);
    if (str.includes(',') || str.includes('"') || str.includes('\n')) {
      return `"${str.replace(/"/g, '""')}"`;
    }
    return str;
  };

  const lines: string[] = [];

  // 1. Holdings
  lines.push('=== HOLDINGS ===');
  lines.push('Ticker,Name,ISIN,Quantity,AvgPrice,CurrentPrice,MarketValue,PPL,Yield(%),AnnualDividend,Sector,Industry');
  for (const h of holdings) {
    lines.push([
      escapeCsv(h.ticker),
      escapeCsv(h.name),
      escapeCsv(h.isin),
      h.quantity,
      h.average_price,
      h.current_price,
      h.market_value,
      h.ppl,
      h.dividend_yield,
      h.annual_dividend,
      escapeCsv(h.sector),
      escapeCsv(h.industry)
    ].join(','));
  }
  lines.push('');

  // 2. Dividends
  lines.push('=== DIVIDENDS ===');
  lines.push('PaymentDate,Ticker,Amount,Currency,Status,Source');
  for (const d of divs) {
    lines.push([
      escapeCsv(d.payment_date),
      escapeCsv(d.ticker),
      d.amount,
      escapeCsv(d.currency),
      escapeCsv(d.status),
      escapeCsv(d.source)
    ].join(','));
  }
  lines.push('');

  // 3. Transactions
  lines.push('=== TRANSACTIONS ===');
  lines.push('Date,Type,Ticker,Quantity,Price,TotalAmount,Currency');
  for (const t of txs) {
    lines.push([
      escapeCsv(t.date),
      escapeCsv(t.type),
      escapeCsv(t.ticker),
      t.quantity ?? '',
      t.price ?? '',
      t.total_amount,
      escapeCsv(t.currency)
    ].join(','));
  }

  return lines.join('\n');
}

export async function getUpcomingForecastDividends(limit: number = 50): Promise<DividendEvent[]> {
  const res = await apiGet<ApiDividendsResponse>('/dividends/expected');
  return res.dividends.slice(0, limit).map(toDividend);
}

interface ApiPlannerMonth {
  month: string;
  month_name: string;
  total_amount: number;
  received_amount: number;
  expected_amount: number;
  is_gap: boolean;
  gap_amount: number;
  recommendations: PlannerHoldingRecommendation[];
}

interface ApiIncomePlanner {
  monthly_average: number;
  total_annual_income: number;
  currency: string;
  gap_months_count: number;
  months: ApiPlannerMonth[];
}

export async function getIncomePlannerData(): Promise<IncomePlannerData> {
  const planner = await apiGet<ApiIncomePlanner>('/analytics/income-planner');

  // The core has no notion of "days without a payout": those days and the
  // candidates that could fill them are derived here.
  const [dividends, holdings] = await Promise.all([getDividends(), getHoldings()]);
  const ownedTickers = new Set<string>(holdings.map((h) => h.ticker.toUpperCase()));

  const paidDays: Record<string, Set<number>> = {};
  for (const div of dividends) {
    if (!div.payment_date) continue;
    const monthKey = div.payment_date.slice(0, 7);
    const day = parseInt(div.payment_date.slice(8, 10), 10);
    if (Number.isNaN(day) || day < 1 || day > 31) continue;
    if (!paidDays[monthKey]) {
      paidDays[monthKey] = new Set<number>();
    }
    paidDays[monthKey].add(day);
  }

  const t212CatalogSet = await loadCatalogSet();
  const dynamicCandidates = await loadValidatedCandidates();

  const months: PlannerMonth[] = planner.months.map((month) => {
    const [yearStr, monthStr] = month.month.split('-');
    const daysInMonth = getDaysInMonth(parseInt(yearStr, 10), parseInt(monthStr, 10));
    const days = paidDays[month.month] ?? new Set<number>();
    const suggestions: MissingDaySuggestion[] = getMissingDaySuggestions(
      month.month,
      days,
      ownedTickers,
      t212CatalogSet,
      30,
      dynamicCandidates
    );
    return {
      ...month,
      missing_days_count: Math.max(0, daysInMonth - days.size),
      missing_day_suggestions: suggestions,
    };
  });

  return {
    monthly_average: planner.monthly_average,
    total_annual_income: planner.total_annual_income,
    currency: planner.currency,
    gap_months_count: planner.gap_months_count,
    months,
  };
}

/** The Trading 212 catalog cache (used to mark suggestions as verified). */
async function loadCatalogSet(): Promise<Set<string> | undefined> {
  try {
    const cached = await getSetting('t212_instruments_cache', '');
    if (cached) {
      const parsed = JSON.parse(cached);
      if (Array.isArray(parsed) && parsed.length > 0) {
        return new Set(parsed.map((s: string) => String(s).toUpperCase()));
      }
    }
    const catalogJson = await getSetting('t212_instruments_catalog', '');
    if (catalogJson) {
      const parsed = JSON.parse(catalogJson);
      if (Array.isArray(parsed) && parsed.length > 0) {
        return new Set(parsed.map((item: any) => String(item.ticker).toUpperCase()));
      }
    }
  } catch {
    // ignore
  }
  return undefined;
}

/** The validated dividend candidates of the last discovery sync. */
async function loadValidatedCandidates(): Promise<ValidatedFutureInvestment[] | undefined> {
  try {
    const candidatesStr = await getSetting('future_investment_candidates', '');
    if (!candidatesStr) {
      return undefined;
    }
    const parsed = JSON.parse(candidatesStr);
    if (!Array.isArray(parsed) || parsed.length === 0) {
      return undefined;
    }
    // ponytail: filter out UFI and zombie/stale dividend candidates
    return parsed.filter((c: ValidatedFutureInvestment) => {
      if (c.ticker.toUpperCase() === 'UFI' || c.name?.toUpperCase().includes('UNIFI')) return false;
      if (!c.dividend_yield || c.dividend_yield <= 0) return false;
      if (c.last_dividend_date) {
        const diffDays = (Date.now() - new Date(c.last_dividend_date).getTime()) / (1000 * 60 * 60 * 24);
        if (diffDays > 460) return false;
      }
      return true;
    });
  } catch {
    return undefined;
  }
}

export async function clearDatabase(): Promise<void> {
  // The core owns the portfolio data; the credentials stay in place.
  await apiPost('/system/factory-reset', { clear_credentials: false });

  const db = await getDb();
  await db.execAsync(`
    DELETE FROM settings WHERE key NOT IN (
      'app_version',
      't212_instruments_cache',
      't212_instruments_catalog',
      'future_investment_candidates',
      'future_investment_last_synced'
    );
    DROP TABLE IF EXISTS holdings;
    DROP TABLE IF EXISTS transactions;
    DROP TABLE IF EXISTS dividend_events;
    DROP TABLE IF EXISTS sync_log;
  `);
}
