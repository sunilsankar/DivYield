/**
 * HTTP client for the DivYield Rust core.
 *
 * The core is loaded by the app itself (`Core.start()`) and serves its API on
 * the loopback interface, so the app talks to it over plain HTTP.
 */

const BASE_URL = 'http://127.0.0.1:1430/api/v1';
/** The core boots in the background; give it a moment to come up. */
const CORE_READY_TIMEOUT_MS = 20000;

let readyPromise: Promise<void> | null = null;

async function ping(): Promise<boolean> {
  try {
    const res = await fetch(`${BASE_URL}/health`, { method: 'GET' });
    return res.ok;
  } catch {
    return false;
  }
}

/** Waits for the Rust core to answer; rejects when it does not come up. */
export function waitForCore(): Promise<void> {
  if (!readyPromise) {
    readyPromise = (async () => {
      const deadline = Date.now() + CORE_READY_TIMEOUT_MS;
      while (Date.now() < deadline) {
        if (await ping()) {
          return;
        }
        await new Promise((resolve) => setTimeout(resolve, 300));
      }
      throw new Error('The DivYield core did not start.');
    })().catch((err) => {
      // Let a later call retry instead of caching the failure forever.
      readyPromise = null;
      throw err;
    });
  }
  return readyPromise;
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  await waitForCore();
  const res = await fetch(`${BASE_URL}${path}`, {
    ...init,
    headers: {
      Accept: 'application/json',
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
  });
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(`API ${res.status} ${path}: ${body}`);
  }
  return (await res.json()) as T;
}

export function apiGet<T>(path: string): Promise<T> {
  return request<T>(path);
}

export function apiPost<T>(path: string, body?: unknown): Promise<T> {
  return request<T>(path, { method: 'POST', body: JSON.stringify(body ?? {}) });
}

export function apiDelete<T>(path: string): Promise<T> {
  return request<T>(path, { method: 'DELETE' });
}
