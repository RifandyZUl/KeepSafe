import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// In development the browser calls `/api/v1` on this origin and Vite proxies
// it to the local API process. In production the reverse proxy (Caddy in the
// reference deployment) routes `/api/v1/*` to the API service instead.
const apiTarget = process.env.API_PROXY_TARGET ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [tailwindcss(), sveltekit()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/api/v1': {
        target: apiTarget,
        changeOrigin: false
      }
    }
  },
  // `npm run preview` mirrors the same-origin `/api/v1` routing of production
  // for local smoke tests of the built app. Production uses adapter-node behind
  // the reverse proxy (see infra/deploy/Caddyfile).
  preview: {
    port: 4173,
    strictPort: true,
    proxy: {
      '/api/v1': {
        target: apiTarget,
        changeOrigin: false
      }
    }
  },
  test: {
    include: ['src/**/*.test.ts'],
    environment: 'node'
  }
});
