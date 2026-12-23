import { fail } from '@sveltejs/kit';
import { apiRequest, fieldErrors } from '#lib/server/api';
import type { Actions, PageServerLoad } from './$types';

export const load: PageServerLoad = async ({ url }) => {
  return { token: url.searchParams.get('token') ?? '' };
};

export const actions: Actions = {
  default: async (event) => {
    const form = await event.request.formData();
    const result = await apiRequest<null>(event, '/auth/verify-email', {
      method: 'POST',
      body: {
        token: String(form.get('token') ?? ''),
        password: String(form.get('password') ?? '')
      }
    });
    if (!result.ok) {
      return fail(result.status, {
        done: false,
        linkDead: result.error?.code === 'invalid_token',
        message: result.error?.message ?? 'Email tidak dapat diverifikasi.',
        fields: fieldErrors(result.error)
      });
    }
    return { done: true, linkDead: false, message: '', fields: {} as Record<string, string> };
  }
};
