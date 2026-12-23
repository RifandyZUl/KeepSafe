import { loadJson } from '#lib/server/api';
import type { ExportRequestView } from '#lib/types';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
  const exports = await loadJson<{ items: ExportRequestView[] }>(event, '/privacy/export');
  return { exports: exports.items };
};
