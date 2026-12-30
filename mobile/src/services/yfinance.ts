// Yahoo Finance client for mobile (rate-limited, no API key required)

import { DividendGrowthPeriod } from '../types';

export interface YahooDividendProjection {
  ticker: string;
  companyName: string;
  paymentDate: string; // YYYY-MM-DD
  amountPerShare: number;
  projectedTotal: number;
  frequency: string; // 'Monthly' | 'Quarterly' | 'Semi-Annual' | 'Annual'
}

export interface YahooEnrichmentResult {
  ticker: string;
  yahooTicker: string;
  sector?: string;
  industry?: string;
  regularMarketPrice?: number;
  dividendYield?: number;
  annualDividend?: number;
  payoutFrequency?: string;
  hasChart?: boolean;
  divGrowth1y?: number | null;
  divGrowth5y?: number | null;
  divGrowthHistory?: string | null;
  futureDividends: YahooDividendProjection[];
}

// Map Trading 212 ticker format to Yahoo Finance ticker
export function mapT212ToYahoo(ticker: string): string {
  if (!ticker) return '';
  const t = ticker.trim().toUpperCase();

  // Common overrides
  const overrides: Record<string, string> = {
    FB: 'META',
    GOOG: 'GOOGL',
  };
  if (overrides[t]) return overrides[t];

  // Strip exchange suffix if formatted like TICKER_US, TICKER_NL, etc.
  if (t.includes('_')) {
    const [sym, exch] = t.split('_');
    const suffixMap: Record<string, string> = {
      US: '',
      NL: '.AS',
      UK: '.L',
      GB: '.L',
      DE: '.DE',
      FR: '.PA',
      ES: '.MC',
      IT: '.MI',
      CH: '.SW',
      BE: '.BR',
    };
    if (exch in suffixMap) return `${sym}${suffixMap[exch]}`;
    return sym;
  }

  // T212 often uses lowercase trailing letter for exchange: e.g. ASMLa -> ASML.AS
  const raw = ticker.trim();
  const lastChar = raw.slice(-1);
  const base = raw.slice(0, -1).toUpperCase();

  if (lastChar === 'a' && base.length >= 2) return `${base}.AS`;
  if (lastChar === 'l' && base.length >= 2) return `${base}.L`;
  if (lastChar === 'd' && base.length >= 2) return `${base}.DE`;
  if (lastChar === 'p' && base.length >= 2) return `${base}.PA`;
  if (lastChar === 'e' && base.length >= 2) return `${base}.MC`;

  return t;
}

// Rate limiter: delay between external requests to avoid 429
const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

// Global pacer: keeps at least REQUEST_GAP_MS between two request starts
// (~6 calls/sec) and shares 429 backoff across workers, matching rust/src/yahoo.rs.
const REQUEST_GAP_MS = 167;
let lastStart = 0;
let backoffUntil = 0;
let chain: Promise<void> = Promise.resolve();

function noteBackoff(waitMs: number): void {
  backoffUntil = Math.max(backoffUntil, Date.now() + waitMs);
}

function paceRequest(): Promise<void> {
  chain = chain.then(async () => {
    const wait = Math.max(lastStart + REQUEST_GAP_MS, backoffUntil) - Date.now();
    if (wait > 0) {
      await new Promise((resolve) => setTimeout(resolve, wait));
    }
    lastStart = Date.now();
  });
  return chain;
}

export async function fetchWithRetry(url: string, retries = 2): Promise<any> {
  for (let i = 0; i <= retries; i++) {
    try {
      await paceRequest();
      const res = await fetch(url, {
        headers: {
          'User-Agent': 'DivYield-Mobile/1.1.0',
          Accept: 'application/json',
        },
      });

      if (res.status === 429) {
        if (i < retries) {
          noteBackoff(1200 * (i + 1));
          continue;
        }
      }
      if (!res.ok) return null;
      return await res.json();
    } catch {
      if (i < retries) await delay(800 * (i + 1));
    }
  }
  return null;
}

// Fetch Sector and Industry via search API
export async function fetchSectorIndustry(yahooTicker: string): Promise<{ sector?: string; industry?: string }> {
  try {
    const url = `https://query2.finance.yahoo.com/v1/finance/search?q=${encodeURIComponent(yahooTicker)}`;
    const data = await fetchWithRetry(url, 1);
    const quote = data?.quotes?.find((q: any) => q.symbol === yahooTicker || q.symbol?.startsWith(yahooTicker)) || data?.quotes?.[0];
    return {
      sector: quote?.sector || undefined,
      industry: quote?.industry || undefined,
    };
  } catch {
    return {};
  }
}

export function projectFutureDividends(
  t212Ticker: string,
  companyName: string,
  divList: { amount: number; date: Date }[],
  shares: number = 0,
  regularMarketPrice?: number
): {
  futureDividends: YahooDividendProjection[];
  frequency: string;
  annualDividend?: number;
  dividendYield?: number;
} {
  const futureDividends: YahooDividendProjection[] = [];
  let frequency = 'Quarterly';
  let annualDividend: number | undefined = undefined;
  let dividendYield: number | undefined = undefined;

  if (!divList || divList.length === 0) {
    return { futureDividends, frequency, annualDividend, dividendYield };
  }

  const sorted = [...divList].sort((a, b) => a.date.getTime() - b.date.getTime());
  const lastDiv = sorted[sorted.length - 1];

  // ponytail: reject stale dividends older than 15 months (460 days) to prevent zombie dividend payers like UFI
  const daysSinceLastDiv = (Date.now() - lastDiv.date.getTime()) / (1000 * 60 * 60 * 24);
  if (daysSinceLastDiv > 460) {
    return { futureDividends: [], frequency: 'None', annualDividend: 0, dividendYield: 0 };
  }

  const lastAmount = lastDiv.amount;

  // Determine payout frequency from historical intervals
  if (sorted.length >= 2) {
    const intervals: number[] = [];
    for (let i = 1; i < sorted.length; i++) {
      const diffDays = Math.round((sorted[i].date.getTime() - sorted[i - 1].date.getTime()) / (1000 * 60 * 60 * 24));
      if (diffDays > 10) intervals.push(diffDays);
    }
    if (intervals.length > 0) {
      const avgInterval = intervals.reduce((a, b) => a + b, 0) / intervals.length;
      if (avgInterval <= 45) frequency = 'Monthly';
      else if (avgInterval <= 120) frequency = 'Quarterly';
      else if (avgInterval <= 240) frequency = 'Semi-Annual';
      else frequency = 'Annual';
    }
  }

  const paymentsPerYear = frequency === 'Monthly' ? 12 : frequency === 'Quarterly' ? 4 : frequency === 'Semi-Annual' ? 2 : 1;
  let adjustedLastAmount = lastAmount;
  let adjustedAnnual = adjustedLastAmount * paymentsPerYear;
  if (regularMarketPrice && regularMarketPrice > 0 && adjustedAnnual / regularMarketPrice > 0.5) {
    adjustedAnnual /= 100;
  }
  annualDividend = adjustedAnnual;
  if (regularMarketPrice && regularMarketPrice > 0) {
    dividendYield = Number(((annualDividend / regularMarketPrice) * 100).toFixed(2));
  }

  const projectedPerShare =
    regularMarketPrice && regularMarketPrice > 0 && lastAmount / regularMarketPrice > 0.5
      ? lastAmount / 100
      : lastAmount;

  // Project next 12 months of dividends using day intervals consistent with backend
  // ponytail: fixed step day projection matching backend intervals
  const stepDays = paymentsPerYear === 12 ? 30 : paymentsPerYear === 4 ? 91 : paymentsPerYear === 2 ? 182 : 365;
  const stepMs = stepDays * 24 * 60 * 60 * 1000;
  const now = new Date();
  let nextDate = new Date(lastDiv.date.getTime() + stepMs);

  // Advance to the next future date
  while (nextDate <= now) {
    nextDate = new Date(nextDate.getTime() + stepMs);
  }

  const oneYearAhead = new Date(now.getTime() + 365 * 24 * 60 * 60 * 1000);

  while (nextDate <= oneYearAhead) {
    const dateStr = nextDate.toISOString().slice(0, 10);
    futureDividends.push({
      ticker: t212Ticker,
      companyName: companyName || t212Ticker,
      paymentDate: dateStr,
      amountPerShare: projectedPerShare,
      projectedTotal: Number((projectedPerShare * (shares > 0 ? shares : 1)).toFixed(2)),
      frequency,
    });
    nextDate = new Date(nextDate.getTime() + stepMs);
  }

  return { futureDividends, frequency, annualDividend, dividendYield };
}

function shiftYearsBack(date: Date, years: number): Date {
  const targetYear = date.getUTCFullYear() - years;
  const month = date.getUTCMonth();
  const lastDay = new Date(Date.UTC(targetYear, month + 1, 0)).getUTCDate();
  const day = Math.min(date.getUTCDate(), lastDay);
  return new Date(Date.UTC(targetYear, month, day, 23, 59, 59, 999));
}

export function computeDividendGrowthMetrics(
  divList: { amount: number; date: Date }[],
  now: Date = new Date()
): {
  growth1y: number | null;
  growth5y: number | null;
  history: DividendGrowthPeriod[];
} {
  const valid = divList.filter(
    (d) => d.amount > 0 && !Number.isNaN(d.date.getTime()) && d.date.getTime() <= now.getTime()
  );
  if (valid.length === 0) {
    return { growth1y: null, growth5y: null, history: [] };
  }

  let latestMs = 0;
  for (const d of valid) {
    const t = d.date.getTime();
    if (t > latestMs) latestMs = t;
  }
  const daysSinceLast = (now.getTime() - latestMs) / (1000 * 60 * 60 * 24);
  if (daysSinceLast > 460) {
    return { growth1y: null, growth5y: null, history: [] };
  }

  const round2 = (n: number) => Math.round(n * 100) / 100;
  const round4 = (n: number) => Math.round(n * 10000) / 10000;

  // Infer expected payouts per year so partial launch years stay excluded.
  const sortedDates = Array.from(new Set(valid.map((d) => d.date.toISOString().slice(0, 10)))).sort();
  let minCount = 1;
  if (sortedDates.length >= 2) {
    const lastMs = Date.parse(sortedDates[sortedDates.length - 1]);
    const refMs = Date.parse(
      sortedDates.length >= 4 ? sortedDates[sortedDates.length - 4] : sortedDates[sortedDates.length - 2]
    );
    const avgGapDays = (lastMs - refMs) / (1000 * 60 * 60 * 24) / (sortedDates.length >= 4 ? 3 : 1);
    if (avgGapDays < 45) minCount = 9;
    else if (avgGapDays < 120) minCount = 3;
    else if (avgGapDays < 240) minCount = 2;
  }

  const bounds: Array<{ start: Date; end: Date }> = [];
  const sums: number[] = [];
  const counts: number[] = [];
  for (let k = 0; k < 6; k++) {
    const end = shiftYearsBack(now, k);
    const start = shiftYearsBack(now, k + 1);
    bounds.push({ start, end });
    let sum = 0;
    let cnt = 0;
    for (const d of valid) {
      const t = d.date.getTime();
      if (t > start.getTime() && t <= end.getTime()) {
        sum += d.amount;
        cnt += 1;
      }
    }
    sums.push(sum);
    counts.push(cnt);
  }

  const isComplete = (k: number) => sums[k] > 0 && counts[k] >= minCount;
  if (sums[0] <= 0) {
    return { growth1y: null, growth5y: null, history: [] };
  }

  const growth1y = isComplete(0) && isComplete(1) ? round2(((sums[0] - sums[1]) / sums[1]) * 100) : null;
  const growth5y =
    isComplete(0) && isComplete(5) ? round2((Math.pow(sums[0] / sums[5], 1 / 5) - 1) * 100) : null;

  const history: DividendGrowthPeriod[] = [];
  for (let k = 0; k < 5; k++) {
    const g =
      isComplete(k) && isComplete(k + 1)
        ? round2(((sums[k] - sums[k + 1]) / sums[k + 1]) * 100)
        : null;
    history.push({
      years_ago: k,
      period_start: bounds[k].start.toISOString().slice(0, 10),
      period_end: bounds[k].end.toISOString().slice(0, 10),
      per_share: round4(sums[k]),
      growth_percent: g,
    });
  }

  return { growth1y, growth5y, history };
}

// Fetch Dividend History and project upcoming dividends for the next 12 months
export async function enrichInstrument(
  t212Ticker: string,
  companyName?: string | null,
  shares: number = 0,
  cachedProfile?: { sector?: string | null; industry?: string | null }
): Promise<YahooEnrichmentResult | null> {
  const yahooTicker = mapT212ToYahoo(t212Ticker);
  if (!yahooTicker) return null;

  try {
    const hasCachedProfile = Boolean(cachedProfile?.sector && cachedProfile?.industry);
    const chartPromise = fetchWithRetry(
      `https://query2.finance.yahoo.com/v8/finance/chart/${encodeURIComponent(yahooTicker)}?interval=1mo&range=10y&events=div`,
      2
    );
    const [secInd, chartData] = await Promise.all([
      hasCachedProfile
        ? Promise.resolve({
            sector: cachedProfile?.sector || undefined,
            industry: cachedProfile?.industry || undefined,
          })
        : fetchSectorIndustry(yahooTicker),
      chartPromise,
    ]);

    const result = chartData?.chart?.result?.[0];
    const meta = result?.meta;
    const regularMarketPrice = meta?.regularMarketPrice || undefined;

    const rawDividends = result?.events?.dividends;
    let divProjections: YahooDividendProjection[] = [];
    let frequency = 'Quarterly';
    let annualDividend: number | undefined = undefined;
    let dividendYield: number | undefined = undefined;
    let hasChart = false;
    let divGrowth1y: number | null = null;
    let divGrowth5y: number | null = null;
    let divGrowthHistory: string | null = null;

    if (result) {
      hasChart = true;
    }

    if (rawDividends && typeof rawDividends === 'object') {
      const divList = Object.values(rawDividends)
        .map((d: any) => ({
          amount: Number(d.amount) || 0,
          date: new Date(Number(d.date) * 1000),
        }))
        .filter(d => d.amount > 0 && !Number.isNaN(d.date.getTime()));

      const proj = projectFutureDividends(
        t212Ticker,
        companyName || t212Ticker,
        divList,
        shares,
        regularMarketPrice
      );
      divProjections = proj.futureDividends;
      frequency = proj.frequency;
      annualDividend = proj.annualDividend;
      dividendYield = proj.dividendYield;

      const growthMetrics = computeDividendGrowthMetrics(divList);
      divGrowth1y = growthMetrics.growth1y;
      divGrowth5y = growthMetrics.growth5y;
      divGrowthHistory =
        growthMetrics.history.length > 0 ? JSON.stringify(growthMetrics.history) : null;
    }

    return {
      ticker: t212Ticker,
      yahooTicker,
      sector: secInd?.sector,
      industry: secInd?.industry,
      regularMarketPrice,
      dividendYield,
      annualDividend,
      payoutFrequency: frequency,
      hasChart,
      divGrowth1y,
      divGrowth5y,
      divGrowthHistory,
      futureDividends: divProjections,
    };
  } catch (err) {
    console.warn(`[yfinance] Failed to enrich ${t212Ticker}:`, err);
    return null;
  }
}
