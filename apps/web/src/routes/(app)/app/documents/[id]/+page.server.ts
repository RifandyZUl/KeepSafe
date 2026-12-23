import { error } from '@sveltejs/kit';
import { loadJson } from '#lib/server/api';
import type { DocumentDetailView, ItemView, Page, WarrantyView } from '#lib/types';
import type { PageServerLoad } from './$types';

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export const load: PageServerLoad = async (event) => {
  const id = event.params.id;
  if (!UUID_RE.test(id)) error(404, 'Dokumen tidak ditemukan.');

  const [doc, items, warranties] = await Promise.all([
    loadJson<DocumentDetailView>(event, `/documents/${id}`),
    loadJson<Page<ItemView>>(event, '/items?limit=100'),
    loadJson<Page<WarrantyView>>(event, '/warranties?limit=100')
  ]);

  return {
    doc,
    items: items.items,
    warranties: warranties.items
  };
};
