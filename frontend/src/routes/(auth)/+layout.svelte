<script lang="ts">
  import Brand from '#lib/components/Brand.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ThemeToggle from '#lib/components/ThemeToggle.svelte';

  let { children } = $props();
</script>

<div class="flex min-h-screen flex-col">
  <header class="brand-bar">
    <div class="mx-auto flex w-full max-w-5xl items-center justify-between px-4 py-3 sm:px-6">
      <Brand />
      <div class="flex items-center gap-1.5">
        <ThemeToggle />
        <a href="/" class="btn btn-ghost btn-sm">
          <Icon name="arrow-left" size={15} /> Kembali ke beranda
        </a>
      </div>
    </div>
  </header>

  <main id="main" class="flex flex-1 items-start justify-center px-4 pb-16 pt-8 sm:items-center sm:px-6 sm:pt-0">
    <div class="w-full max-w-md">
      {@render children()}
    </div>
  </main>

  <footer class="mx-auto w-full max-w-5xl px-4 pb-8 text-center text-xs text-ink-faint sm:px-6">
    <p>
      <a class="link" href="/legal/privacy">Kebijakan Privasi</a>
      <span aria-hidden="true"> · </span>
      <a class="link" href="/legal/terms">Ketentuan Penggunaan</a>
      <span aria-hidden="true"> · </span>
      Pratinjau beta
    </p>
  </footer>
</div>
