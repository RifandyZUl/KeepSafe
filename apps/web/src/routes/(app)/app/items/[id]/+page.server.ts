import { error } from '@sveltejs/kit';
import { apiRequest, loadJson } from '$lib/server/api';
import type { DocumentView, ItemView, Page, WarrantyView } from '$lib/types';
import type { PageServerLoad } from './$types';

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export const load: PageServerLoad = async (event) => {
  const id = event.params.id;
  if (!UUID_RE.test(id)) error(404, 'Barang tidak ditemukan.');

  const [item, warranties, documents] = await Promise.all([
    loadJson<ItemView>(event, `/items/${id}`),
    loadJson<Page<WarrantyView>>(event, `/warranties?item_id=${id}&limit=50`),
    loadJson<Page<DocumentView>>(event, `/documents?item_id=${id}&limit=100`)
  ]);

  // Warranty-linked documents may not carry `item_id`; fetch titles for any
  // document referenced by a warranty that is not in the item document list.
  const titles: Record<string, string> = Object.fromEntries(
    documents.items.map((doc) => [doc.id, doc.title])
  );
  const missing = new Set<string>();
  for (const warranty of warranties.items) {
    for (const docId of warranty.document_ids) {
      if (!(docId in titles)) missing.add(docId);
    }
  }
  const extras = await Promise.all(
    [...missing].slice(0, 30).map(async (docId) => {
      const result = await apiRequest<DocumentView>(event, `/documents/${docId}`);
      return result.ok && result.data ? ([docId, result.data.title] as const) : null;
    })
  );
  for (const extra of extras) {
    if (extra) titles[extra[0]] = extra[1];
  }

  return {
    item,
    warranties: warranties.items,
    documents: documents.items,
    documentTitles: titles
  };
};
