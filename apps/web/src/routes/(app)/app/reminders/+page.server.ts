import { loadJson } from '$lib/server/api';
import type { ReminderListResponse } from '$lib/types';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
  const filter = event.url.searchParams.get('filter') === 'unread' ? 'unread' : 'all';
  const reminders = await loadJson<ReminderListResponse>(event, `/reminders?filter=${filter}`);
  return {
    reminders: reminders.items,
    unreadCount: reminders.unread_count,
    filter
  };
};
