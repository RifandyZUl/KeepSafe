import adapter from '@sveltejs/adapter-node';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// In development the browser calls `/api/v1` on this origin and Vite proxies
// it to the local API process. In production the reverse proxy (Caddy in the
// reference deployment) routes `/api/v1/*` to the API service instead.
const apiTarget = process.env.API_PROXY_TARGET ?? 'http://127.0.0.1:8080';

// `vite dev` passes `dev` in argv; `vite build` and adapter-node do not.
const dev = process.argv.includes('dev');

export default defineConfig({
  plugins: [
    tailwindcss(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({ out: 'build', precompress: false }),
      // SvelteKit's built-in CSRF origin check for form submissions stays on.
      // Content-Security-Policy is generated with hashes for the built app. The
      // development server injects inline HMR scripts, so only there we relax
      // script-src/style-src; production builds never include 'unsafe-inline'.
      csp: {
        mode: 'auto',
        directives: {
          'default-src': ['self'],
          'script-src': dev ? ['self', 'unsafe-inline'] : ['self'],
          'style-src': dev ? ['self', 'unsafe-inline'] : ['self'],
          'img-src': ['self', 'data:'],
          // Small font subsets are inlined by Vite as data: URLs; fonts cannot execute.
          'font-src': ['self', 'data:'],
          // SvelteKit's route announcer and Svelte's `style:` directives use style
          // attributes; <style> elements and external stylesheets stay same-origin.
          'style-src-attr': ['unsafe-inline'],
          'connect-src': dev ? ['self', 'ws:', 'wss:'] : ['self'],
          'object-src': ['none'],
          'base-uri': ['self'],
          'form-action': ['self'],
          'frame-ancestors': ['none']
        }
      }
    })
  ],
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
