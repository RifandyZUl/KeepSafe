import { fail } from '@sveltejs/kit';
import { apiRequest, fieldErrors } from '$lib/server/api';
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

    const localFields: Record<string, string> = {};
    if (password.length < 15) {
      localFields.new_password = 'Kata sandi minimal 15 karakter. Gunakan frasa yang mudah Anda ingat.';
    }
    if (password !== confirm) {
      localFields.confirm_password = 'Konfirmasi kata sandi tidak sama.';
    }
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
