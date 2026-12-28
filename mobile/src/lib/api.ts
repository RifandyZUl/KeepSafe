import type { ApiErrorBody, UserView } from '#lib/types';

const DEMO_URL = 'https://keepsafe-demo.vercel.app';
export const SERVER_URL = (process.env.EXPO_PUBLIC_SERVER_URL || DEMO_URL).replace(/\/+$/, '');
/** Bukan rahasia: halaman masuk demo menampilkannya ke semua pengunjung. */
export const DEMO_LOGIN =
  SERVER_URL === DEMO_URL ? { email: 'demo@example.com', password: 'lihat-lihat-keepsafe' } : null;

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    /** Pesan per kolom formulir. */
    readonly fields: Record<string, string> = {}
  ) {
    super(message);
  }
}

export interface Options {
  token?: string;
  json?: unknown;
  /** Isi berkas mentah, dikirim dengan PUT. */
  bytes?: Uint8Array<ArrayBuffer>;
  headers?: Record<string, string>;
  signal?: AbortSignal;
}

export async function api<T>(path: string, { token, json, bytes, headers, signal }: Options = {}): Promise<T> {
  // Server demo bisa butuh belasan detik untuk bangun; foto butuh waktu di jaringan lambat.
  const timeout = new AbortController();
  const timer = setTimeout(() => timeout.abort(), bytes ? 180_000 : 40_000);
  const cancel = () => timeout.abort();
  signal?.addEventListener('abort', cancel);
  try {
    const response = await fetch(`${SERVER_URL}/api/v1${path}`, {
      method: bytes ? 'PUT' : json === undefined ? 'GET' : 'POST',
      // Hanya token: cookie akan mengaktifkan pemeriksaan CSRF milik web.
      credentials: 'omit',
      headers: {
        ...(token && { Authorization: `Bearer ${token}` }),
        ...(json !== undefined && { 'Content-Type': 'application/json' }),
        ...(bytes && { 'Content-Type': 'application/octet-stream' }),
        ...headers
      },
      body: bytes ?? (json === undefined ? undefined : JSON.stringify(json)),
      signal: timeout.signal
    });
    const body = response.status === 204 ? null : await response.json().catch(() => null);
    if (!response.ok) {
      const failure: ApiErrorBody | undefined = body?.error;
      throw new ApiError(
        failure?.message ?? `Server menjawab dengan kode ${response.status}.`,
        response.status,
        Object.fromEntries((failure?.fields ?? []).map((item) => [item.field, item.message]))
      );
    }
    return body as T;
  } catch (error) {
    if (error instanceof ApiError) throw error;
    throw new ApiError('Server tidak terjangkau. Periksa koneksi Anda, lalu coba lagi.', 0);
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener('abort', cancel);
  }
}

export interface TokenResponse {
  token: string;
  expires_at: string;
  user: UserView;
}
