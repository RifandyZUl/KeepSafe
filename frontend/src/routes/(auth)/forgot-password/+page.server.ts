import { fail } from '@sveltejs/kit';
import { apiRequest, fieldErrors } from '#lib/server/api';
import type { MessageResponse } from '#lib/types';
import type { Actions } from './$types';

export const actions: Actions = {
  default: async (event) => {
    const form = await event.request.formData();
    const email = String(form.get('email') ?? '').trim();
    if (!email) {
      return fail(422, {
        email,
        sent: false,
        message: 'Masukkan alamat email Anda.',
        fields: { email: 'Email wajib diisi.' } as Record<string, string>
      });
    }
    const result = await apiRequest<MessageResponse>(event, '/auth/password/forgot', {
      method: 'POST',
      body: { email }
    });
    if (!result.ok) {
      return fail(result.status, {
        email,
        sent: false,
        message: result.error?.message ?? 'Permintaan tidak dapat diproses.',
        fields: fieldErrors(result.error)
      });
    }
    return {
      email,
      sent: true,
      message: result.data?.message ?? 'Jika email terdaftar, kami telah mengirim tautan atur ulang.',
      fields: {} as Record<string, string>
    };
  }
};
