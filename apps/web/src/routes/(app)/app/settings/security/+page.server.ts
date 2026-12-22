import { loadJson } from '$lib/server/api';
import type { SessionView } from '$lib/types';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
  const sessions = await loadJson<{ items: SessionView[] }>(event, '/auth/sessions');
  return { sessions: sessions.items };
};
