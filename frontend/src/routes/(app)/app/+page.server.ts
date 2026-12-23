import { loadJson } from '#lib/server/api';
import type { DashboardView } from '#lib/types';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
  const dashboard = await loadJson<DashboardView>(event, '/dashboard');
  return { dashboard };
};
