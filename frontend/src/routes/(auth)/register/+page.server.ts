import { fail } from '@sveltejs/kit';
import { newPasswordErrors } from '#lib/password';
import { apiRequest, fieldErrors } from '#lib/server/api';
import type { MessageResponse } from '#lib/types';
import type { Actions } from './$types';

export const actions: Actions = {
  default: async (event) => {
    const form = await event.request.formData();
    const email = String(form.get('email') ?? '').trim();
    const password = String(form.get('password') ?? '');
    const confirm = String(form.get('confirm_password') ?? '');
    const timezone = String(form.get('timezone') ?? 'Asia/Jakarta');
    const values = { email, timezone };

    const localFields = newPasswordErrors('password', password, confirm);
    if (!email) localFields.email = 'Email wajib diisi.';
    if (Object.keys(localFields).length > 0) {
      return fail(422, {
        ...values,
        sent: false,
        message: 'Periksa kembali isian yang ditandai.',
        fields: localFields
      });
    }

    const result = await apiRequest<MessageResponse>(event, '/auth/register', {
      method: 'POST',
      body: { email, password, timezone }
    });
    if (!result.ok) {
      return fail(result.status, {
        ...values,
        sent: false,
        message: result.error?.message ?? 'Pendaftaran tidak dapat diproses.',
        fields: fieldErrors(result.error)
      });
    }
    return { sent: true, email, timezone, message: '', fields: {} as Record<string, string> };
  }
};
