// Browser-side API client.
//
// Requests go to the same origin (`/api/v1/...`) with `credentials: 'same-origin'`
// so the HttpOnly session cookie is sent and the browser adds the `Origin`
// header automatically on unsafe methods. No cross-origin request is ever made.

import { goto } from '$app/navigation';
import type { ApiErrorBody } from './types';

export type ApiFailure = {
  ok: false;
  status: number;
  code: string;
  message: string;
  fields: { field: string; message: string }[];
  requestId: string;
};

export type ApiSuccess<T> = { ok: true; status: number; data: T };
/** Hasil aksi yang ditampilkan halaman sebagai pemberitahuan atau galat. */
export type Outcome = { notice?: string; error?: string };
export type ApiResult<T> = ApiSuccess<T> | ApiFailure;

export interface ApiOptions {
  body?: unknown;
  headers?: Record<string, string>;
  /** Send the user to the login page on 401 (for authenticated pages). */
  redirectOn401?: boolean;
}

export const API_BASE = '/api/v1';

export async function api<T = void>(
  method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE',
  path: string,
  options: ApiOptions = {}
): Promise<ApiResult<T>> {
  const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
  let body: BodyInit | undefined;
  if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    body = JSON.stringify(options.body);
  }

  let response: Response;
  try {
    response = await fetch(`${API_BASE}${path}`, {
      method,
      headers,
      body,
      credentials: 'same-origin'
    });
  } catch {
    return {
      ok: false,
      status: 0,
      code: 'network_error',
      message: 'Tidak dapat terhubung ke server. Periksa koneksi Anda lalu coba lagi.',
      fields: [],
      requestId: ''
    };
  }

  if (response.status === 204) {
    return { ok: true, status: 204, data: undefined as T };
  }

  let parsed: unknown = null;
  try {
    parsed = await response.json();
  } catch {
    parsed = null;
  }

  if (response.ok) {
    return { ok: true, status: response.status, data: parsed as T };
  }

  const envelope = (parsed as { error?: ApiErrorBody } | null)?.error;
  const failure: ApiFailure = {
    ok: false,
    status: response.status,
    code: envelope?.code ?? 'unknown_error',
    message: envelope?.message ?? 'Terjadi kendala di server. Coba lagi beberapa saat lagi.',
    fields: envelope?.fields ?? [],
    requestId: envelope?.request_id ?? response.headers.get('x-request-id') ?? ''
  };

  if (response.status === 401 && options.redirectOn401) {
    const next = encodeURIComponent(window.location.pathname + window.location.search);
    await goto(`/login?next=${next}`, { invalidateAll: true });
  }

  return failure;
}

/** Galat per kolom sebagai peta, siap dipakai formulir. */
export function fieldErrors(failure: ApiFailure): Record<string, string> {
  return Object.fromEntries(failure.fields.map(({ field, message }) => [field, message]));
}

export function failureMessage(failure: ApiFailure): string {
  if (failure.requestId) {
    return `${failure.message} (kode: ${failure.code}, ID permintaan: ${failure.requestId})`;
  }
  return failure.message;
}
