import { defineEnvVars } from '@sveltejs/kit/env';

const optional = (value: string | undefined) => value;

export const variables = defineEnvVars({
  API_INTERNAL_URL: { schema: optional },
  PUBLIC_BASE_URL: { schema: optional }
});
