import { defineEnvVars } from '@sveltejs/kit/env';

const optional = (value: string | undefined) => value;

export const variables = defineEnvVars({
  API_INTERNAL_URL: { schema: optional },
  PUBLIC_BASE_URL: { schema: optional },
  /** Shown on the legal pages and in the footer. */
  CONTACT_EMAIL: { schema: optional },
  /** Same switch as the API: only `true` shows the sign-up links. */
  ALLOW_REGISTRATION: { schema: optional },
  /** Public demo only: the login page then offers the shared account. */
  DEMO_PASSWORD: { schema: optional }
});
