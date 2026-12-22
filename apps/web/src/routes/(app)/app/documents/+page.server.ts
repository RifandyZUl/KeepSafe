import { loadJson } from '$lib/server/api';
import type { DocumentView, ItemView, Page } from '$lib/types';
import type { PageServerLoad } from './$types';

const CATEGORIES = ['receipt', 'warranty_card', 'manual', 'other_safe'];
const STATUSES = ['pending_upload', 'scanning', 'available', 'rejected', 'failed'];

export const load: PageServerLoad = async (event) => {
  const q = event.url.searchParams;
  const search = (q.get('search') ?? '').trim();
  const rawCategory = q.get('category') ?? '';
  const rawStatus = q.get('status') ?? '';
  const category = CATEGORIES.includes(rawCategory) ? rawCategory : '';
  const status = STATUSES.includes(rawStatus) ? rawStatus : '';
  const itemId = q.get('item') ?? '';
  const cursor = q.get('cursor') ?? '';

  const params = new URLSearchParams({ limit: '30' });
  if (search) params.set('search', search);
  if (category) params.set('category', category);
  if (status) params.set('status', status);
  if (itemId) params.set('item_id', itemId);
  if (cursor) params.set('cursor', cursor);

  const [docs, items] = await Promise.all([
    loadJson<Page<DocumentView>>(event, `/documents?${params.toString()}`),
    loadJson<Page<ItemView>>(event, '/items?limit=100')
  ]);

  return {
    documents: docs.items,
    nextCursor: docs.next_cursor,
    items: items.items,
    filters: { search, category, status, itemId, cursor }
  };
};
