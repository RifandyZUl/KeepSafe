import { ALLOW_REGISTRATION } from '$app/env/private';

export const load = () => ({ canRegister: ALLOW_REGISTRATION === 'true' });
