import { redirect } from '@sveltejs/kit';
import { apiRequest } from '#lib/server/api';
import type { RequestHandler } from './$types';

/** Server-side logout: revokes the session in the API and clears the cookie. */
export const POST: RequestHandler = async (event) => {
  await apiRequest(event, '/auth/logout', { method: 'POST', body: {} });
  redirect(303, '/login');
};
