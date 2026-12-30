import { DividendEvent, Holding, SyncProgress, Transaction } from '../types';
import {
  batchUpdateHoldingEnrichment,
  batchUpsertDividends,
  batchUpsertHoldings,
  batchUpsertTransactions,
  getDb,
  getSetting,
  replaceForecastDividends,
  setSetting,
  tryAcquireSyncLock,
  releaseSyncLock,
} from './database';
import { getCredentials } from './secureStore';
import { Trading212Client } from './trading212';
import { enrichInstrument, YahooEnrichmentResult } from './yfinance';
import { scheduleUpcomingDividends } from './notifications';

let isSyncingActive = false;

export async function runSync(onProgress?: (progress: SyncProgress) => void): Promise<{
  success: boolean;
  message: string;
  holdingsCount?: number;
  dividendsCount?: number;
}> {
  if (isSyncingActive) {
    return { success: false, message: 'Sync is already running' };
  }

  const acquired = await tryAcquireSyncLock();
  if (!acquired) {
    return { success: false, message: 'Sync is already running' };
  }

  isSyncingActive = true;
  const updateProgress = (step: number, message: string) => {
    if (onProgress) {
      onProgress({
        is_syncing: true,
        current_step: step,
        total_steps: 8,
        step_message: message,
      });
    }
  };

  try {
    const creds = await getCredentials();
    if (!creds || !creds.apiKey) {
      throw new Error('Please configure your Trading 212 API key in Settings.');
    }

    const client = new Trading212Client(creds);
    const db = await getDb();

    // Load cached metadata, existing holding profiles (for ISIN & Yahoo sector reuse),
    // and known external IDs sequentially so expo-sqlite never hits lock contention.
    const existingHoldingRows = await db.getAllAsync<{
      ticker: string;
      isin: string | null;
      sector: string | null;
      industry: string | null;
    }>('SELECT ticker, isin, sector, industry FROM holdings');
    const knownTxRows = await db.getAllAsync<{ external_id: string }>(
      'SELECT external_id FROM transactions WHERE external_id IS NOT NULL'
    );
    const knownDivRows = await db.getAllAsync<{ external_id: string }>(
      "SELECT external_id FROM dividend_events WHERE source = 'TRADING212' AND external_id IS NOT NULL"
    );
    const cachedCatalogStr = await getSetting('t212_instruments_catalog', '');
    const cachedFetchedAtStr = await getSetting('t212_instruments_fetched_at', '0');

    const existingProfileByTicker = new Map<
      string,
      { isin: string | null; sector: string | null; industry: string | null }
    >();
    for (const row of existingHoldingRows) {
      existingProfileByTicker.set(row.ticker, {
        isin: row.isin,
        sector: row.sector,
        industry: row.industry,
      });
    }
    const knownTxIds = new Set(knownTxRows.map((r) => r.external_id));
    const knownDivIds = new Set(knownDivRows.map((r) => r.external_id));

    const INSTRUMENTS_TTL_MS = 24 * 60 * 60 * 1000;
    const cacheAgeMs = Date.now() - (Number(cachedFetchedAtStr) || 0);
    let cachedCatalog: Array<{ ticker: string; name: string; type?: string; currency: string }> =
      [];
    if (cachedCatalogStr && cacheAgeMs >= 0 && cacheAgeMs < INSTRUMENTS_TTL_MS) {
      try {
        const parsed = JSON.parse(cachedCatalogStr);
        if (Array.isArray(parsed) && parsed.length > 0) {
          cachedCatalog = parsed;
        }
      } catch {
        // fall back to fresh fetch below
      }
    }

    // Fetch every Trading 212 source at once: the requests are independent and
    // the client paces them.
    const safe = async <T,>(label: string, promise: Promise<T>, fallback: T): Promise<T> => {
      try {
        return await promise;
      } catch (e) {
        console.warn(`${label}:`, e);
        return fallback;
      }
    };

    updateProgress(1, 'Fetching account, portfolio & history...');
    const [cash, fetchedInstruments, portfolio, rawOrders, rawCashTxs, rawDividends] =
      await Promise.all([
        client.getCash(),
        cachedCatalog.length > 0
          ? Promise.resolve<
              Array<{ ticker: string; name: string; isin: string; currencyCode: string; type?: string }> | null
            >(null)
          : safe('Metadata fetch fallback', client.getInstruments(), []),
        client.getPortfolio(),
        safe(
          'Orders fetch warning',
          client.getAllOrders(8, (items) =>
            knownTxIds.size > 0 &&
            items.every((item) => {
              const order = item.order || item;
              const status = (order.status || '').toUpperCase();
              return status === 'FILLED' && order.id != null && knownTxIds.has(`t212-ord-${order.id}`);
            })
          ),
          []
        ),
        safe(
          'Cash transactions warning',
          client.getAllTransactions(8, (items) =>
            knownTxIds.size > 0 &&
            items.every((item) => item.id != null && knownTxIds.has(`t212-tx-${item.id}`))
          ),
          []
        ),
        safe(
          'Dividends fetch warning',
          client.getAllDividends(100, (items) =>
            knownDivIds.size > 0 &&
            items.every((item) => {
              const key = item.reference
                ? `t212-div-${item.reference}`
                : item.id != null
                ? `t212-div-${item.id}`
                : null;
              return key !== null && knownDivIds.has(key);
            })
          ),
          []
        ),
      ]);

    // Step 1: Cash balances
    const accountCurrency = cash.currency || 'EUR';
    await setSetting('account_currency', accountCurrency);
    await setSetting('account_free_cash', String(cash.free || 0));
    await setSetting('account_total_cash', String(cash.total || 0));
    await setSetting('account_ppl', String(cash.ppl || 0));

    // Step 2: Instruments metadata
    updateProgress(2, 'Loading instrument metadata & ISINs...');
    const metaMap = new Map<string, { name: string; isin?: string; currency: string; type?: string }>();
    const instrumentCurrencies = new Map<string, string>();

    let instruments = fetchedInstruments;
    if (instruments === null) {
      for (const inst of cachedCatalog) {
        metaMap.set(inst.ticker, {
          name: inst.name,
          currency: inst.currency,
          type: inst.type,
        });
        instrumentCurrencies.set(inst.ticker, inst.currency);
      }
      // Refresh full catalog only if a holding isn't covered by cache.
      if (portfolio.some((pos) => !metaMap.has(pos.ticker))) {
        instruments = await safe('Metadata fetch fallback', client.getInstruments(), []);
        metaMap.clear();
        instrumentCurrencies.clear();
      }
    }

    if (instruments && instruments.length > 0) {
      for (const inst of instruments) {
        metaMap.set(inst.ticker, {
          name: inst.name,
          isin: inst.isin,
          currency: inst.currencyCode,
          type: inst.type,
        });
        instrumentCurrencies.set(inst.ticker, inst.currencyCode);
      }

      // Cache instrument tickers for instant future investment candidate verification
      // ponytail: json-stringified ticker array in settings; dedicated table if catalog expands
      const t212Tickers = instruments.map((i) => i.ticker);
      await setSetting('t212_instruments_cache', JSON.stringify(t212Tickers));

      // Cache STOCK and ETF catalog for background future investment discovery
      const stockEtfCatalog = instruments
        .filter((i) => !i.type || i.type === 'STOCK' || i.type === 'ETF')
        .map((i) => ({
          ticker: i.ticker,
          name: i.name,
          type: (i.type || 'STOCK') as 'STOCK' | 'ETF',
          currency: i.currencyCode,
        }));
      await setSetting('t212_instruments_catalog', JSON.stringify(stockEtfCatalog));
      await setSetting('t212_instruments_fetched_at', String(Date.now()));
    }

    // Step 3: Portfolio holdings & FX rates
    updateProgress(3, 'Synchronizing open holdings & live FX...');

    // Derive FX rates (defaults match backend DEFAULT_FX_RATES)
    const rates: Record<string, number> = { EUR: 1.0, GBX: 0.0117, GBP: 1.17, USD: 0.90 };
    const currencyTotals: Record<string, { localPnl: number; eurPnl: number }> = {};
    for (const pos of portfolio) {
      const curr = instrumentCurrencies.get(pos.ticker) || 'USD';
      if (curr === 'EUR') continue;

      const localPnl = (pos.currentPrice - pos.averagePrice) * pos.quantity;
      const pureEurPnl = pos.ppl - (pos.fxPpl || 0.0);
      if (Math.abs(localPnl) > 0.01) {
        if (!currencyTotals[curr]) currencyTotals[curr] = { localPnl: 0, eurPnl: 0 };
        currencyTotals[curr].localPnl += localPnl;
        currencyTotals[curr].eurPnl += pureEurPnl;
      }
    }
    for (const [curr, totals] of Object.entries(currencyTotals)) {
      if (Math.abs(totals.localPnl) > 1.0) {
        const derived = totals.eurPnl / totals.localPnl;
        if (derived > 0.0001 && derived < 100.0) {
          rates[curr] = derived;
        }
      }
    }
    if (rates.GBP && !currencyTotals.GBX) rates.GBX = rates.GBP / 100.0;
    if (rates.GBX && !currencyTotals.GBP) rates.GBP = rates.GBX * 100.0;

    const holdings: Holding[] = portfolio.map(pos => {
      const meta = metaMap.get(pos.ticker);
      const existing = existingProfileByTicker.get(pos.ticker);
      const curr = meta?.currency || 'EUR';
      const fx = rates[curr] || 1.0;

      const rawMarketVal = pos.quantity * pos.currentPrice;
      const marketValEur = rawMarketVal * fx;
      const investedEur = marketValEur - pos.ppl;
      const avgPriceEur = pos.quantity > 0 ? investedEur / pos.quantity : 0;
      const currentPriceEur = pos.currentPrice * fx;

      return {
        ticker: pos.ticker,
        name: meta?.name || pos.ticker,
        isin: meta?.isin || existing?.isin || null,
        quantity: pos.quantity,
        average_price: avgPriceEur,
        current_price: currentPriceEur,
        market_value: marketValEur,
        currency: 'EUR',
        fx_rate: fx,
        ppl: pos.ppl,
        provider: 'TRADING212',
        external_id: pos.ticker,
      };
    });
    await batchUpsertHoldings(holdings);

    // Step 4: Orders history
    updateProgress(4, 'Synchronizing filled orders...');
    const orderTxs: Transaction[] = [];
    for (const item of rawOrders) {
      const order = item.order || item;
      const fill = item.fill || {};
      const status = (order.status || '').toUpperCase();
      if (status !== 'FILLED') continue;

      const side = (order.side || 'BUY').toUpperCase();
      const ticker = order.ticker;
      const qty = fill.quantity || order.quantity || 0;
      const price = fill.price || order.price || 0;
      const walletImpact = fill.walletImpact || 0;
      const totalAmount = Math.abs(walletImpact) || qty * price;
      const date = fill.filledAt || order.createdAt || new Date().toISOString();
      const extId = `t212-ord-${order.id || Math.random()}`;

      orderTxs.push({
        type: side === 'SELL' ? 'SELL' : 'BUY',
        ticker,
        quantity: qty,
        price,
        total_amount: totalAmount,
        currency: accountCurrency,
        date,
        provider: 'TRADING212',
        external_id: extId,
      });
    }
    if (orderTxs.length > 0) {
      await batchUpsertTransactions(orderTxs);
    }

    // Step 5: Cash transactions (Deposits, interest, withdrawals)
    updateProgress(5, 'Synchronizing deposits & cash flow...');
    const cashTxs: Transaction[] = [];
    for (const item of rawCashTxs) {
      const rawType = (item.type || '').toUpperCase();
      let txType: Transaction['type'] = 'CASH';
      if (rawType.includes('INTEREST')) txType = 'INTEREST';
      else if (rawType.includes('DIVIDEND')) txType = 'DIVIDEND';

      const amount = Math.abs(item.amount || 0);
      const date = item.dateTime || item.date || new Date().toISOString();
      const extId = `t212-tx-${item.id || Math.random()}`;

      cashTxs.push({
        type: txType,
        ticker: item.ticker || null,
        total_amount: amount,
        currency: accountCurrency,
        date,
        provider: 'TRADING212',
        external_id: extId,
        notes: item.type,
      });
    }
    if (cashTxs.length > 0) {
      await batchUpsertTransactions(cashTxs);
    }

    // Step 6: Received Dividends
    updateProgress(6, 'Synchronizing received dividends...');
    const divEvents: DividendEvent[] = [];
    for (const item of rawDividends) {
      const ticker = item.ticker;
      // ponytail: normalize Trading 212 credited dividends to account currency (EUR) using broker amountInEuro or derived FX
      let amountEur = 0;
      if (typeof item.amountInEuro === 'number' && item.amountInEuro > 0) {
        amountEur = Number(item.amountInEuro.toFixed(2));
      } else if (typeof item.amount === 'number' && item.amount > 0) {
        const divCurr = item.currency || instrumentCurrencies.get(ticker) || 'EUR';
        const fx = rates[divCurr] || 1.0;
        amountEur = Number((item.amount * fx).toFixed(2));
      }
      const rawDate = item.paidOn || item.dateTime || '';
      const date = rawDate.slice(0, 10);
      const extId = item.reference
        ? `t212-div-${item.reference}`
        : item.id
        ? `t212-div-${item.id}`
        : `t212-div-${ticker}_${date}_${amountEur}`;

      if (ticker && amountEur > 0 && date) {
        divEvents.push({
          ticker,
          amount: amountEur,
          currency: 'EUR',
          payment_date: date,
          status: 'RECEIVED',
          source: 'TRADING212',
          external_id: extId,
        });
      }
    }
    if (divEvents.length > 0) {
      await batchUpsertDividends(divEvents);
    }

    // Step 7: Enrich with Yahoo Finance (sectors, industries, and future dividend projections)
    updateProgress(7, 'Enriching with Yahoo Finance (sectors & future dividends)...');
    // Match desktop core concurrency (WORKERS = 8) and reuse known sector/industry from SQLite.
    const ENRICH_WORKERS = 8;
    const enrichmentResults: Array<YahooEnrichmentResult | null> = new Array(holdings.length).fill(null);
    let nextIndex = 0;
    const worker = async () => {
      while (nextIndex < holdings.length) {
        const i = nextIndex++;
        const h = holdings[i];
        try {
          const trading212Ticker = h.external_id || h.ticker;
          const cachedProfile = existingProfileByTicker.get(h.ticker);
          enrichmentResults[i] = await enrichInstrument(
            trading212Ticker,
            h.name,
            h.quantity,
            cachedProfile
          );
        } catch (enrichErr) {
          console.warn(`[Sync] Enrichment skipped for ${h.ticker}:`, enrichErr);
        }
      }
    };
    await Promise.all(Array.from({ length: Math.min(ENRICH_WORKERS, holdings.length) }, worker));

    const holdingUpdates: Array<{
      ticker: string;
      sector?: string;
      industry?: string;
      dividend_yield?: number;
      annual_dividend?: number;
      payout_frequency?: string;
      has_chart?: boolean;
      div_growth_1y?: number | null;
      div_growth_5y?: number | null;
      div_growth_history?: string | null;
    }> = [];
    const forecastDividends: DividendEvent[] = [];

    for (let i = 0; i < holdings.length; i++) {
      const h = holdings[i];
      const enriched = enrichmentResults[i];
      if (enriched) {
        // ponytail: annual_dividend in holdings represents total EUR dividend income for the position
        const fxRate = typeof h.fx_rate === 'number' && h.fx_rate > 0 ? h.fx_rate : 1.0;
        const totalAnnualDividendEur =
          typeof enriched.annualDividend === 'number' && enriched.annualDividend > 0
            ? Number((enriched.annualDividend * h.quantity * fxRate).toFixed(2))
            : undefined;
        holdingUpdates.push({
          ticker: h.ticker,
          sector: enriched.sector,
          industry: enriched.industry,
          dividend_yield: enriched.dividendYield,
          annual_dividend: totalAnnualDividendEur,
          payout_frequency: enriched.payoutFrequency,
          has_chart: enriched.hasChart,
          div_growth_1y: enriched.divGrowth1y ?? null,
          div_growth_5y: enriched.divGrowth5y ?? null,
          div_growth_history: enriched.divGrowthHistory ?? null,
        });

        for (const proj of enriched.futureDividends) {
          // Apply FX conversion to base account currency (EUR) matching desktop backend
          const amountEur = Number((proj.projectedTotal * fxRate).toFixed(2));
          forecastDividends.push({
            ticker: proj.ticker,
            amount: amountEur,
            currency: 'EUR',
            payment_date: proj.paymentDate,
            status: 'EXPECTED',
            source: 'YFINANCE',
            external_id: `yf_${proj.ticker}_${proj.paymentDate}`,
          });
        }
      }
    }

    await batchUpdateHoldingEnrichment(holdingUpdates);
    // ponytail: always replace forecasts so sold holdings do not leave orphaned projections
    await replaceForecastDividends(forecastDividends);

    // Step 8: Finalizing & updating sync log
    updateProgress(8, 'Finalizing sync & cache...');
    const nowIso = new Date().toISOString();
    await setSetting('last_synced', nowIso);
    await setSetting('trading212_sync_status', 'success');

    await db.runAsync(
      `INSERT INTO sync_log (provider, status, items_synced) VALUES (?, ?, ?)`,
      'TRADING212',
      'success',
      holdings.length + divEvents.length + forecastDividends.length
    );

    try {
      await scheduleUpcomingDividends();
    } catch {
      // ignore notification schedule warning
    }

    return {
      success: true,
      message: `Synced ${holdings.length} holdings, ${divEvents.length} dividends, and ${forecastDividends.length} forecasts.`,
      holdingsCount: holdings.length,
      dividendsCount: divEvents.length,
    };
  } catch (err: any) {
    const errorMsg = err.message || 'Sync failed';
    try {
      const db = await getDb();
      await db.runAsync(
        `INSERT INTO sync_log (provider, status, items_synced, error_message) VALUES (?, ?, ?, ?)`,
        'TRADING212',
        'error',
        0,
        errorMsg
      );
    } catch {
      // ignore logging failure during error
    }
    throw err;
  } finally {
    isSyncingActive = false;
    await releaseSyncLock().catch(() => {});
    if (onProgress) {
      onProgress({
        is_syncing: false,
        current_step: 8,
        total_steps: 8,
        step_message: 'Sync completed',
        last_synced: new Date().toISOString(),
      });
    }
  }
}
