import { loadJson } from '$lib/server/api';
import type { ItemView, Page } from '$lib/types';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
  const search = (event.url.searchParams.get('search') ?? '').trim();
  const cursor = event.url.searchParams.get('cursor') ?? '';
  const params = new URLSearchParams({ limit: '50' });
  if (search) params.set('search', search);
  if (cursor) params.set('cursor', cursor);
  const page = await loadJson<Page<ItemView>>(event, `/items?${params.toString()}`);
  return { items: page.items, nextCursor: page.next_cursor, search, cursor };
};
