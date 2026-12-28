import { fail } from '@sveltejs/kit';
import { newPasswordErrors } from '#lib/password';
import { apiRequest, fieldErrors } from '#lib/server/api';
import type { Actions, PageServerLoad } from './$types';

export const load: PageServerLoad = async ({ url }) => {
  return { token: url.searchParams.get('token') ?? '' };
};

export const actions: Actions = {
  default: async (event) => {
    const form = await event.request.formData();
    const token = String(form.get('token') ?? '');
    const password = String(form.get('new_password') ?? '');
    const confirm = String(form.get('confirm_password') ?? '');

    if (!token) {
      return fail(400, {
        done: false,
        message: 'Token atur ulang tidak ditemukan pada tautan ini. Minta tautan baru.',
        fields: {} as Record<string, string>
      });
    }

    const localFields = newPasswordErrors('new_password', password, confirm);
    if (Object.keys(localFields).length > 0) {
      return fail(422, {
        done: false,
        message: 'Periksa kembali isian yang ditandai.',
        fields: localFields
      });
    }

    const result = await apiRequest<null>(event, '/auth/password/reset', {
      method: 'POST',
      body: { token, new_password: password }
    });
    if (!result.ok) {
      return fail(result.status, {
        done: false,
        message: result.error?.message ?? 'Kata sandi tidak dapat diatur ulang.',
        fields: fieldErrors(result.error)
      });
    }
    return { done: true, message: '', fields: {} as Record<string, string> };
  }
};
