import * as SecureStore from 'expo-secure-store';
import { apiDelete, apiGet, apiPost } from './api';

/**
 * Trading 212 credentials.
 *
 * The device keeps its own copy (the settings screen has to show and edit
 * them); the Rust core keeps an encrypted copy of its own for the background
 * sync.
 */

const TOKEN_KEY = 'dy_t212_auth_token';
const SECRET_KEY = 'dy_t212_auth_pass';
const ENV_KEY = 'dy_t212_env';

export interface Trading212Credentials {
  apiKey: string;
  apiSecret: string;
  environment: 'live' | 'demo';
}

interface ConnectionsResponse {
  trading212: {
    configured: boolean;
    environment: string;
    masked_key: string;
  };
}

export async function saveCredentials(
  apiKey: string,
  apiSecret: string,
  environment: 'live' | 'demo'
): Promise<void> {
  await SecureStore.setItemAsync(TOKEN_KEY, apiKey);
  await SecureStore.setItemAsync(SECRET_KEY, apiSecret);
  await SecureStore.setItemAsync(ENV_KEY, environment);
  try {
    await apiPost('/credentials/trading212', {
      api_key: apiKey,
      api_secret: apiSecret,
      environment,
    });
  } catch (err) {
    console.warn('Could not hand the credentials to the core:', err);
  }
}

export async function getCredentials(): Promise<Trading212Credentials | null> {
  const apiKey = await SecureStore.getItemAsync(TOKEN_KEY);
  if (!apiKey) {
    return null;
  }
  const apiSecret = (await SecureStore.getItemAsync(SECRET_KEY)) ?? '';
  const environment = ((await SecureStore.getItemAsync(ENV_KEY)) ?? 'live') as 'live' | 'demo';
  return { apiKey, apiSecret, environment };
}

export async function hasCredentials(): Promise<boolean> {
  const local = await getCredentials();
  if (local) {
    // One-time migration: an install that predates the core still has its
    // credentials in the device store.
    try {
      const conn = await apiGet<ConnectionsResponse>('/connections');
      if (!conn.trading212.configured) {
        await apiPost('/credentials/trading212', {
          api_key: local.apiKey,
          api_secret: local.apiSecret,
          environment: local.environment,
        });
      }
    } catch (err) {
      console.warn('Could not hand the credentials to the core:', err);
    }
    return true;
  }
  try {
    const conn = await apiGet<ConnectionsResponse>('/connections');
    return !!conn.trading212.configured;
  } catch {
    return false;
  }
}

export async function deleteCredentials(): Promise<void> {
  await SecureStore.deleteItemAsync(TOKEN_KEY).catch(() => undefined);
  await SecureStore.deleteItemAsync(SECRET_KEY).catch(() => undefined);
  await SecureStore.deleteItemAsync(ENV_KEY).catch(() => undefined);
  try {
    await apiDelete('/credentials/trading212');
  } catch (err) {
    console.warn('Could not remove the credentials from the core:', err);
  }
}

/** Tests the given (not yet stored) credentials against Trading 212. */
export async function testCredentials(
  apiKey: string,
  apiSecret: string,
  environment: 'live' | 'demo'
): Promise<{ ok: boolean; message: string }> {
  try {
    const res = await apiPost<{ status: string; message: string }>('/credentials/trading212/test', {
      api_key: apiKey,
      api_secret: apiSecret,
      environment,
    });
    return { ok: res.status === 'connected', message: res.message };
  } catch (err: any) {
    return { ok: false, message: err?.message || 'Could not reach the core.' };
  }
}
