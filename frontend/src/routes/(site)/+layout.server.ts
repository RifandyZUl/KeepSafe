import { ALLOW_REGISTRATION, CONTACT_EMAIL } from '$app/env/private';

export const load = () => ({
  contactEmail: CONTACT_EMAIL || 'belum diisi pengelola',
  canRegister: ALLOW_REGISTRATION === 'true'
});
