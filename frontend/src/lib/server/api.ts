// Server-side API access for SvelteKit loads and form actions.
//
// The browser-facing API base (`/api/v1`) is on the same origin in every
// environment; on the server we call the API through an internal URL and
// explicitly forward only the session cookie, the proxy's X-Forwarded-For, and the
// browser's Origin header (required by the API's CSRF check for unsafe methods).

import { API_INTERNAL_URL, PUBLIC_BASE_URL } from '$app/env/private';
import { error, redirect, type RequestEvent } from '@sveltejs/kit';
import type { ApiErrorBody } from '#lib/types';

export function apiBase(): string {
  const raw = API_INTERNAL_URL ?? 'http://127.0.0.1:8080/api/v1';
  return raw.replace(/\/+$/, '');
}

export interface ApiResult<T> {
  ok: boolean;
  status: number;
  data: T | null;
  error: ApiErrorBody | null;
}

interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
}

/** Call the API on behalf of the current browser request. */
export async function apiRequest<T>(
  event: RequestEvent,
  path: string,
  options: RequestOptions = {}
): Promise<ApiResult<T>> {
  const method = options.method ?? 'GET';
  const headers = new Headers({ accept: 'application/json' });
  const cookie = event.request.headers.get('cookie');
  if (cookie) headers.set('cookie', cookie);
  // The API limits attempts per visitor address. Without this header it only sees
  // the web server, and one visitor could use up everybody's attempts.
  const forwardedFor = event.request.headers.get('x-forwarded-for');
  if (forwardedFor) headers.set('x-forwarded-for', forwardedFor);

  const unsafe = method !== 'GET';
  if (unsafe) {
    // The API requires the exact public origin. Browsers send `Origin` for
    // form POSTs; fall back to the configured public URL, then the request URL.
    const origin =
      event.request.headers.get('origin') ?? PUBLIC_BASE_URL ?? event.url.origin;
    headers.set('origin', origin);
    if (options.body !== undefined) headers.set('content-type', 'application/json');
  }

  let response: Response;
  try {
    response = await fetch(`${apiBase()}${path}`, {
      method,
      headers,
      body: options.body !== undefined ? JSON.stringify(options.body) : undefined
    });
  } catch {
    return {
      ok: false,
      status: 503,
      data: null,
      error: {
        code: 'api_unreachable',
        message: 'Layanan KeepSafe sedang tidak dapat dihubungi. Coba lagi beberapa saat lagi.',
        request_id: ''
      }
    };
  }

  for (const value of response.headers.getSetCookie()) {
    event.locals.pendingCookies.push(value);
  }

  if (response.status === 204) {
    return { ok: true, status: 204, data: null, error: null };
  }

  let parsed: unknown = null;
  try {
    parsed = await response.json();
  } catch {
    parsed = null;
  }

  if (response.ok) {
    return { ok: true, status: response.status, data: parsed as T, error: null };
  }

  const body = parsed as { error?: ApiErrorBody } | null;
  const apiError: ApiErrorBody =
    body?.error && typeof body.error.message === 'string'
      ? body.error
      : {
          code: 'unknown_error',
          message: 'Terjadi kendala di server. Coba lagi beberapa saat lagi.',
          request_id: ''
        };
  return { ok: false, status: response.status, data: null, error: apiError };
}

/**
 * Fetch JSON for a page load. A 401 redirects to the login page (keeping the
 * requested path only if it is a local `/app` path) and other failures render
 * the nearest error page.
 */
export async function loadJson<T>(event: RequestEvent, path: string): Promise<T> {
  const result = await apiRequest<T>(event, path);
  if (result.ok && result.data !== null) return result.data;
  if (result.status === 401) {
    redirect(303, `/login?next=${encodeURIComponent(event.url.pathname + event.url.search)}`);
  }
  if (result.status === 404) {
    error(404, 'Data yang Anda cari tidak ditemukan atau bukan milik akun Anda.');
  }
  error(result.status >= 500 ? 503 : result.status, result.error?.message ?? 'Gagal memuat data.');
}

/** Only allow redirects back into the authenticated area. */
export function safeNext(value: string | null | undefined): string {
  if (!value) return '/app';
  if (!value.startsWith('/app') || value.startsWith('//') || value.includes('\\')) return '/app';
  return value;
}

/** Map API field errors into a `{ field: message }` record for form rendering. */
export function fieldErrors(body: ApiErrorBody | null): Record<string, string> {
  const out: Record<string, string> = {};
  for (const item of body?.fields ?? []) {
    if (!out[item.field]) out[item.field] = item.message;
  }
  return out;
}
