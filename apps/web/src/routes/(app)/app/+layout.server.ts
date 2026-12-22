import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = async ({ locals }) => {
  // `hooks.server.ts` verifies the session with the API and redirects
  // unauthenticated visitors before this load runs.
  return { user: locals.user! };
};
