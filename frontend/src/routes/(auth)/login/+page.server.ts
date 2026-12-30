import { DEMO_PASSWORD } from '$app/env/private';
import { fail, redirect } from '@sveltejs/kit';
import { apiRequest, fieldErrors, safeNext } from '#lib/server/api';
import type { UserView } from '#lib/types';
import type { Actions, PageServerLoad } from './$types';

export const load: PageServerLoad = async ({ url }) => {
  return {
    next: safeNext(url.searchParams.get('next')),
    deleted: url.searchParams.get('akun') === 'dihapus',
    demo: DEMO_PASSWORD ? { email: 'demo@example.com', password: DEMO_PASSWORD } : null
  };
};

export const actions: Actions = {
  default: async (event) => {
    const form = await event.request.formData();
    const email = String(form.get('email') ?? '').trim();
    const password = String(form.get('password') ?? '');
    const code = String(form.get('code') ?? '').trim();
    const next = safeNext(String(form.get('next') ?? ''));
    const values = { email, next };

    if (!email || !password) {
      return fail(422, {
        ...values,
        message: 'Email dan kata sandi wajib diisi.',
        fields: {} as Record<string, string>,
        code: ''
      });
    }

    const result = await apiRequest<UserView>(event, '/auth/login', {
      method: 'POST',
      body: { email, password, ...(code && { code }) }
    });
    if (!result.ok) {
      return fail(result.status, {
        ...values,
        message: result.error?.message ?? 'Tidak dapat masuk. Coba lagi.',
        fields: fieldErrors(result.error),
        code: result.error?.code ?? ''
      });
    }
    redirect(303, next);
  }
};
