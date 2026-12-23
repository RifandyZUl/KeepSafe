import { afterEach, expect, it, vi } from 'vitest';
import type { RequestEvent } from '@sveltejs/kit';

vi.mock('$app/env/private', () => ({ API_INTERNAL_URL: 'http://api/api/v1', PUBLIC_BASE_URL: 'http://web' }));
const { apiRequest } = await import('./api');

afterEach(() => vi.unstubAllGlobals());

it('forwards the visitor address, so rate limits are not shared by all visitors', async () => {
  const fetchMock = vi.fn(async (_url: string, _init: RequestInit) => new Response(null, { status: 204 }));
  vi.stubGlobal('fetch', fetchMock);
  const event = {
    request: new Request('http://web/login', { headers: { 'x-forwarded-for': '203.0.113.9' } }),
    url: new URL('http://web/login'),
    locals: { pendingCookies: [] }
  } as unknown as RequestEvent;
  await apiRequest(event, '/auth/login', { method: 'POST', body: {} });
  expect(new Headers(fetchMock.mock.calls[0][1].headers).get('x-forwarded-for')).toBe('203.0.113.9');
});
