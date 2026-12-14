import { SyncProgress } from '../types';
import { apiGet, apiPost } from './api';
import { scheduleUpcomingDividends } from './notifications';

/**
 * The sync pipeline lives in the Rust core: this module triggers it and
 * follows its progress.
 */

interface SyncStatusResponse {
  is_syncing: boolean;
  last_synced: string | null;
  current_step: number;
  total_steps: number;
  step_message: string | null;
  last_result: SyncResult | null;
}

interface SyncResult {
  success: boolean;
  status: string;
  message: string;
  holdings_count: number;
  orders_count: number;
  transactions_count: number;
  dividends_count: number;
  instruments_enriched: number;
  expected_dividends_added: number;
  account_currency: string;
  free_cash: number;
  total_cash: number;
  last_synced: string | null;
  error: string | null;
}

export interface SyncOutcome {
  success: boolean;
  message: string;
  holdingsCount?: number;
  dividendsCount?: number;
}

const POLL_INTERVAL_MS = 1000;

export async function runSync(onProgress?: (progress: SyncProgress) => void): Promise<SyncOutcome> {
  const started = await apiPost<SyncResult>('/sync');

  if (!started.success) {
    return { success: false, message: started.message || 'Could not start the synchronization.' };
  }

  let status = await apiGet<SyncStatusResponse>('/sync/status');
  let guard = 0;

  while (status.is_syncing && guard < 3600) {
    guard += 1;
    onProgress?.({
      is_syncing: true,
      current_step: status.current_step,
      total_steps: status.total_steps,
      step_message: status.step_message ?? 'Syncing...',
      last_synced: status.last_synced ?? undefined,
    });
    await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
    status = await apiGet<SyncStatusResponse>('/sync/status');
  }

  const result = status.last_result;

  onProgress?.({
    is_syncing: false,
    current_step: status.current_step,
    total_steps: status.total_steps,
    step_message: status.step_message ?? 'Done',
    last_synced: status.last_synced ?? undefined,
  });

  if (!result) {
    return { success: false, message: 'The synchronization did not report a result.' };
  }

  if (result.success) {
    // The core owns the data; the app only nudges the user about upcoming payouts.
    try {
      await scheduleUpcomingDividends();
    } catch {
      // notifications are best effort
    }
  }

  return {
    success: result.success,
    message: result.message,
    holdingsCount: result.holdings_count,
    dividendsCount: result.dividends_count,
  };
}
