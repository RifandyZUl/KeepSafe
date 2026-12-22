import adapter from '@sveltejs/adapter-node';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

// SvelteKit's documented way to detect the dev server inside svelte.config.js.
// `vite dev` passes `dev` in argv; `vite build` and adapter-node do not.
const dev = process.argv.includes('dev');

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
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
  }
};

export default config;
