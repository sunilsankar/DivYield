import { Trading212Credentials } from '../types';

// Global pacer: keeps at least REQUEST_GAP_MS between two request starts, so
// parallel calls stay inside the provider's rate limit.
// ponytail: one pacing chain per provider; the desktop core paces Yahoo the
// same way (rust/src/yahoo.rs). Raise the gap if Trading 212 answers 429.
const REQUEST_GAP_MS = 150;
let lastStart = 0;
let chain: Promise<void> = Promise.resolve();

function paceRequest(): Promise<void> {
  chain = chain.then(async () => {
    const wait = lastStart + REQUEST_GAP_MS - Date.now();
    if (wait > 0) {
      await new Promise((resolve) => setTimeout(resolve, wait));
    }
    lastStart = Date.now();
  });
  return chain;
}

export class Trading212Client {
  private apiKey: string;
  private apiSecret?: string;
  private baseUrl: string;

  constructor(creds: Trading212Credentials) {
    this.apiKey = creds.apiKey.trim();
    this.apiSecret = creds.apiSecret ? creds.apiSecret.trim() : undefined;
    this.baseUrl =
      creds.environment === 'demo'
        ? 'https://demo.trading212.com/api/v0'
        : 'https://live.trading212.com/api/v0';
  }

  private getAuthHeader(): string {
    if (this.apiSecret) {
      // Basic auth
      return `Basic ${btoa(`${this.apiKey}:${this.apiSecret}`)}`;
    }
    return this.apiKey;
  }

  private async sleep(ms: number): Promise<void> {
    return new Promise(resolve => setTimeout(resolve, ms));
  }

  private async request<T>(path: string, options: { retries?: number } = {}): Promise<T> {
    const { retries = 3 } = options;
    const url = path.startsWith('http')
      ? path
      : `${this.baseUrl}${path.startsWith('/api/v0') ? path.slice('/api/v0'.length) : path}`;
    const headers: Record<string, string> = {
      Authorization: this.getAuthHeader(),
      Accept: 'application/json',
      'User-Agent': 'DivYield-Mobile/1.0.0',
    };

    let attempt = 0;
    while (attempt <= retries) {
      try {
        await paceRequest();

        const res = await fetch(url, { method: 'GET', headers });

        if (res.status === 429) {
          attempt++;
          const retryAfter = Number(res.headers?.get?.('retry-after'));
          const fallbackWait = Math.min(10000, 1500 * attempt);
          const waitTime =
            Number.isFinite(retryAfter) && retryAfter > 0
              ? Math.max(1500, Math.min(15000, retryAfter * 1000))
              : fallbackWait;
          await this.sleep(waitTime);
          continue;
        }

        if (res.status === 401 || res.status === 403) {
          throw new Error('Invalid Trading 212 API credentials or permission denied.');
        }

        if (!res.ok) {
          const body = await res.text().catch(() => '');
          throw new Error(`Trading 212 API error (${res.status}): ${body.slice(0, 100)}`);
        }

        return (await res.json()) as T;
      } catch (err: any) {
        if (attempt >= retries) throw err;
        attempt++;
        await this.sleep(1000 * attempt);
      }
    }

    throw new Error('Trading 212 API request failed after retries.');
  }

  async testConnection(): Promise<{ ok: boolean; message: string; currency?: string }> {
    try {
      const cash = await this.getCash();
      return {
        ok: true,
        message: 'Connected to Trading 212 successfully',
        currency: cash.currency || 'EUR',
      };
    } catch (err: any) {
      return {
        ok: false,
        message: err.message || 'Connection test failed',
      };
    }
  }

  async getCash(): Promise<{ free: number; total: number; ppl: number; result: number; currency: string }> {
    return this.request('/equity/account/cash');
  }

  async getInstruments(): Promise<Array<{
    ticker: string;
    name: string;
    isin: string;
    currencyCode: string;
    type?: string;
  }>> {
    return this.request('/equity/metadata/instruments');
  }

  async getPortfolio(): Promise<Array<{
    ticker: string;
    quantity: number;
    averagePrice: number;
    currentPrice: number;
    ppl: number;
    fxPpl?: number;
    initialFillDate?: string;
  }>> {
    return this.request('/equity/portfolio');
  }

  private async fetchPaginated<T = any>(
    initialPath: string,
    maxPages: number,
    shouldStopOnPage?: (items: T[]) => boolean
  ): Promise<T[]> {
    const items: T[] = [];
    let nextPath: string | null = initialPath;
    let pages = 0;

    while (nextPath && pages < maxPages) {
      try {
        const res: { items?: T[]; nextPagePath?: string | null } = await this.request(nextPath);
        if (res?.items && Array.isArray(res.items)) {
          items.push(...res.items);
          if (res.items.length > 0 && shouldStopOnPage?.(res.items)) {
            break;
          }
        }
        nextPath = res?.nextPagePath || null;
        pages++;
      } catch {
        break;
      }
    }
    return items;
  }

  async getAllOrders(
    maxPages: number = 10,
    shouldStopOnPage?: (items: any[]) => boolean
  ): Promise<Array<any>> {
    return this.fetchPaginated('/equity/history/orders?limit=50', maxPages, shouldStopOnPage);
  }

  async getAllTransactions(
    maxPages: number = 10,
    shouldStopOnPage?: (items: any[]) => boolean
  ): Promise<Array<any>> {
    return this.fetchPaginated('/equity/history/transactions?limit=50', maxPages, shouldStopOnPage);
  }

  async getAllDividends(
    maxPages: number = 15,
    shouldStopOnPage?: (items: any[]) => boolean
  ): Promise<Array<any>> {
    return this.fetchPaginated('/equity/history/dividends?limit=50', maxPages, shouldStopOnPage);
  }
}
